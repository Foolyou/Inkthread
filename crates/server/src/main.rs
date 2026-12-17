mod access;
mod archive;
mod mcp;
mod platform;
use access::Registry;
use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path, Request, State,
        ws::{Message, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use inkthread_application::{Engine, Repository, hash, id, strv};
use inkthread_protocol::{Result, error};
use inkthread_storage_sqlite::Store;
use serde_json::{Value as V, json};
use std::{
    collections::BTreeMap as Map,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
type Db = Arc<Mutex<Registry>>;
#[derive(Clone)]
struct App {
    db: Db,
    origin: String,
    notify: tokio::sync::broadcast::Sender<()>,
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn io<T>(_: T) -> V {
    error("STORAGE_ERROR")
}
fn h<'a>(headers: &'a HeaderMap, key: &str) -> &'a str {
    headers
        .get(key)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}
fn sid(headers: &HeaderMap) -> String {
    hash(
        h(headers, "cookie")
            .split(';')
            .find_map(|s| s.trim().strip_prefix("ink="))
            .unwrap_or_default()
            .as_bytes(),
    )
}
fn bearer(headers: &HeaderMap) -> String {
    hash(
        h(headers, "authorization")
            .strip_prefix("Bearer ")
            .unwrap_or_default()
            .as_bytes(),
    )
}
async fn run<T: Send + 'static>(
    db: Db,
    f: impl FnOnce(&mut Registry) -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(move || f(&mut *db.lock().map_err(io)?))
        .await
        .map_err(io)?
}
fn failure(e: V) -> Response {
    let status = match strv(&e, "error") {
        "LOGIN_REQUIRED" | "ACCESS_DENIED" => 401,
        "WORKSPACE_LOCKED" => 423,
        "RATE_LIMIT" => 429,
        "LEASE_BUSY" | "LEASE_LOST" | "VERSION_CONFLICT" | "PRECONDITION_FAILED" => 409,
        "STORAGE_ERROR" => 500,
        _ => 400,
    };
    (StatusCode::from_u16(status).unwrap(), Json(e)).into_response()
}
async fn guard(State(app): State<App>, req: Request, next: Next) -> Response {
    let hdr = req.headers();
    let origin = h(hdr, "origin");
    let is_mcp = req.uri().path() == "/mcp";
    let session = sid(hdr);
    let binding = h(hdr, "x-ink-session");
    if !binding.is_empty() && binding != &session[..24] {
        return failure(error("SESSION_CHANGED"));
    }
    if h(hdr, "host") != app.origin.split_once("://").unwrap().1
        || (!origin.is_empty() && origin != app.origin)
        || (!is_mcp
            && (req.method() == "POST" || req.uri().path() == "/events")
            && origin != app.origin)
    {
        return failure(error("ACCESS_DENIED"));
    }
    if is_mcp {
        let token = bearer(hdr);
        if let Err(e) = run(app.db, move |r| r.bearer(&token)).await {
            return failure(e);
        }
    }
    let req = if is_mcp {
        let (parts, body) = req.into_parts();
        let Ok(bytes) = axum::body::to_bytes(body, 1024 * 1024).await else {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        };
        Request::from_parts(parts, bytes.into())
    } else {
        req
    };
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert("x-ink-session", session[..24].parse().unwrap());
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    headers.insert(header::CONTENT_SECURITY_POLICY,"default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'".parse().unwrap());
    res
}
async fn login(State(app): State<App>, Json(q): Json<V>) -> Response {
    match run(app.db, move |r| r.login(&q)).await {
        Ok(s) => {
            let secure = if app.origin.starts_with("https:") {
                "; Secure"
            } else {
                ""
            };
            (
                [(
                    header::SET_COOKIE,
                    format!("ink={s}; HttpOnly; SameSite=Strict; Path=/{secure}"),
                )],
                Json(json!({"ok":true})),
            )
                .into_response()
        }
        Err(e) => failure(e),
    }
}
async fn api(State(app): State<App>, headers: HeaderMap, Json(mut q): Json<V>) -> Response {
    let s = sid(&headers);
    let tab = h(&headers, "x-ink-tab").to_owned();
    if tab.is_empty() || tab.len() > 100 {
        return failure(error("MISSING_TAB"));
    }
    let kind = strv(&q, "type").to_owned();
    if kind == "import" {
        q["operation_id"] = json!(hash(q["data"].to_string().as_bytes()))
    }
    match run(app.db, move |r| r.exec(&s, &tab, false, &q)).await {
        Ok(v) => {
            if v.get("continuations").is_some()
                || matches!(kind.as_str(), "logout" | "lock" | "password")
            {
                let _ = app.notify.send(());
            }
            Json(v).into_response()
        }
        Err(e) => failure(e),
    }
}
async fn events(State(app): State<App>, headers: HeaderMap, ws: WebSocketUpgrade) -> Response {
    let s = sid(&headers);
    let mut rx = app.notify.subscribe();
    if run(app.db.clone(), {
        let s = s.clone();
        move |r| r.web(&s)
    })
    .await
    .is_err()
    {
        return failure(error("LOGIN_REQUIRED"));
    }
    ws.on_upgrade(move|mut socket|async move{
 let mut last=None;
 loop{
 let key=s.clone();let Ok(Some(seq))=run(app.db.clone(),move|r|Ok(r.seq(&key))).await else{break};
 if last!=Some(seq)&&socket.send(Message::Text(seq.to_string().into())).await.is_err(){break}
 last=Some(seq);
 tokio::select!{_=rx.recv()=>{},_=tokio::time::sleep(Duration::from_secs(20))=>{},msg=socket.recv()=>{if !matches!(msg,Some(Ok(Message::Pong(_)))){break}}}
 }
 })
}
async fn export(State(app): State<App>, headers: HeaderMap) -> Response {
    let s = sid(&headers);
    match run(app.db, move |r| r.export(&s)).await {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, "application/x-tar"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=Inkthread.tar",
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => failure(e),
    }
}
async fn asset(State(app): State<App>, headers: HeaderMap, Path(k): Path<String>) -> Response {
    let s = sid(&headers);
    match run(app.db, move |r| r.asset(&s, &k)).await {
        Ok(data) => {
            let mime = if data.starts_with(b"\x89PNG") {
                "image/png"
            } else if data.starts_with(b"\xff\xd8") {
                "image/jpeg"
            } else if data.starts_with(b"GIF8") {
                "image/gif"
            } else if data.get(8..12) == Some(b"WEBP") {
                "image/webp"
            } else {
                "application/octet-stream"
            };
            ([(header::CONTENT_TYPE, mime)], data).into_response()
        }
        Err(e) => failure(e),
    }
}
#[derive(rust_embed::RustEmbed)]
#[folder = "../ui/web/"]
struct Site;
async fn site(uri: axum::http::Uri) -> Response {
    let path = match uri.path() {
        "/" => "index.html",
        p => p.trim_start_matches('/'),
    };
    if let Some(file) = Site::get(path) {
        (
            [(
                header::CONTENT_TYPE,
                mime_guess::from_path(path)
                    .first_or_octet_stream()
                    .to_string(),
            )],
            file.data.into_owned(),
        )
            .into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}
#[tokio::main]
async fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "inkthread.json".into());
    let config: V = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).expect("invalid config"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::env::args().len() == 1 => {
            json!({})
        }
        _ => panic!("cannot open configuration"),
    };
    let value = |k: &str, default: &str| config[k].as_str().unwrap_or(default).to_owned();
    let addr = value("listen", "127.0.0.1:8765");
    let origin = value("origin", &format!("http://{addr}"));
    assert!(
        origin.starts_with("https://")
            || origin.starts_with("http://127.0.0.1:") && addr.starts_with("127.0.0.1:"),
        "HTTPS required"
    );
    let dir = PathBuf::from(value("data", "data"));
    let backup = PathBuf::from(value("backups", "backups"));
    let db = Registry::start(dir, backup).expect("open registry");
    let app = App {
        db: Arc::new(Mutex::new(db)),
        origin,
        notify: tokio::sync::broadcast::channel(32).0,
    };
    let router = Router::new()
        .route("/login", post(login))
        .route("/api", post(api))
        .route("/export", post(export))
        .route("/events", get(events))
        .route("/asset/{id}", get(asset))
        .nest_service("/mcp", mcp::service(app.clone()))
        .fallback(get(site))
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind");
    println!("Inkthread listening on {addr}");
    axum::serve(listener, router).await.unwrap();
}
