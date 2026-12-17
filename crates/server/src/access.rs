use super::*;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit,
    aead::{Aead, OsRng, rand_core::RngCore},
};
use serde::{Deserialize, Serialize};
use std::fs;
use zeroize::Zeroizing;
#[derive(Serialize, Deserialize, Clone)]
struct Wrapped {
    salt: String,
    nonce: String,
    cipher: String,
}
#[derive(Serialize, Deserialize, Clone)]
struct Token {
    name: String,
    created: u64,
    expires: u64,
    last: u64,
}
#[derive(Serialize, Deserialize, Clone)]
struct Entry {
    uid: String,
    password: String,
    wrapped: Option<Wrapped>,
    tokens: Map<String, Token>,
}
fn bad<T>(_: T) -> V {
    error("ACCESS_DENIED")
}
fn secret() -> String {
    format!("{}{}", id(), id())
}
fn derive(p: &str, salt: &[u8]) -> Result<ChaCha20Poly1305> {
    let mut key = Zeroizing::new([0; 32]);
    Argon2::default()
        .hash_password_into(p.as_bytes(), salt, key.as_mut())
        .map_err(bad)?;
    Ok(ChaCha20Poly1305::new((&*key).into()))
}
impl Wrapped {
    fn seal(p: &str, key: &str) -> Result<Self> {
        let salt = id();
        let mut nonce = [0; 12];
        OsRng.fill_bytes(&mut nonce);
        let cipher = derive(p, salt.as_bytes())?
            .encrypt((&nonce).into(), key.as_bytes())
            .map_err(bad)?;
        Ok(Self {
            salt,
            nonce: B64.encode(nonce),
            cipher: B64.encode(cipher),
        })
    }
    fn unseal(&self, p: &str) -> Result<Zeroizing<String>> {
        let nonce: [u8; 12] = B64
            .decode(&self.nonce)
            .map_err(bad)?
            .try_into()
            .map_err(bad)?;
        let raw = derive(p, self.salt.as_bytes())?
            .decrypt(
                (&nonce).into(),
                B64.decode(&self.cipher).map_err(bad)?.as_ref(),
            )
            .map_err(bad)?;
        Ok(Zeroizing::new(String::from_utf8(raw).map_err(bad)?))
    }
}
fn password(p: &str) -> Result<String> {
    if p.len() < 10 || p.len() > 512 {
        return Err(error("PASSWORD_LENGTH"));
    }
    Ok(Argon2::default()
        .hash_password(p.as_bytes(), &SaltString::generate(&mut OsRng))
        .map_err(bad)?
        .to_string())
}
fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}
struct Space {
    engine: Engine<Store>,
    key: Option<Zeroizing<String>>,
}
pub struct Registry {
    dir: PathBuf,
    backup: PathBuf,
    accounts: Map<String, Entry>,
    opened: Map<String, Space>,
    sessions: Map<String, (String, u64)>,
    rates: Map<String, (u64, u32)>,
    _guard: fs::File,
}
use crate::platform::{private_dir, write};
impl Registry {
    pub fn start(dir: PathBuf, backup: PathBuf) -> Result<Self> {
        private_dir(&dir)?;
        private_dir(&backup)?;
        let guard = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("instance.lock"))
            .map_err(io)?;
        guard.try_lock().map_err(|_| error("ALREADY_RUNNING"))?;
        let path = dir.join("access.json");
        let accounts: Map<String, Entry> = if path.exists() {
            serde_json::from_slice(&fs::read(path).map_err(io)?).map_err(io)?
        } else {
            Map::new()
        };
        let setup = dir.join("setup.key");
        if !setup.exists() {
            fs::write(setup, secret()).map_err(io)?
        }
        let mut reg = Self {
            dir,
            backup,
            accounts,
            opened: Map::new(),
            sessions: Map::new(),
            rates: Map::new(),
            _guard: guard,
        };
        for (alias, entry) in reg.accounts.clone() {
            if entry.wrapped.is_none() {
                reg.unlock(&alias, "")?
            }
        }
        Ok(reg)
    }
    fn save(&self) -> Result<()> {
        write(&self.dir.join("access.json"), &self.accounts)
    }
    fn unlock(&mut self, alias: &str, p: &str) -> Result<()> {
        if self.opened.contains_key(alias) {
            return Ok(());
        }
        let e = &self.accounts[alias];
        let key = e.wrapped.as_ref().map(|w| w.unseal(p)).transpose()?;
        let db = Store::new(
            &self.dir.join(&e.uid),
            key.as_ref().map(|k| k.as_str()),
            false,
        )?;
        self.opened.insert(
            alias.into(),
            Space {
                engine: Engine::open(db)?,
                key,
            },
        );
        Ok(())
    }
    pub fn rate(&mut self, who: &str, max: u32) -> Result<()> {
        let minute = now() / 60;
        self.rates.retain(|_, v| v.0 == minute);
        let count = &mut self.rates.entry(who.into()).or_insert((minute, 0)).1;
        *count += 1;
        if *count > max {
            return Err(error("RATE_LIMIT"));
        }
        Ok(())
    }
    pub fn login(&mut self, q: &V) -> Result<String> {
        self.rate("login", 20)?;
        let a = strv(q, "workspace");
        let p = strv(q, "password");
        if !valid(a) {
            return Err(error("ACCESS_DENIED"));
        }
        if !strv(q, "setup").is_empty() {
            let setup = fs::read_to_string(self.dir.join("setup.key")).map_err(io)?;
            if setup.trim() != strv(q, "setup") || self.accounts.contains_key(a) {
                return Err(error("ACCESS_DENIED"));
            }
            let uid = id();
            let file = self.dir.join(&uid);
            let restore = strv(q, "restore");
            let mut e = if restore.is_empty() {
                let pw = password(p)?;
                let key = (q["encrypt"] == true).then(|| Zeroizing::new(secret()));
                let wrapped = key.as_ref().map(|k| Wrapped::seal(p, k)).transpose()?;
                Store::new(&file, key.as_ref().map(|k| k.as_str()), true)?;
                Entry {
                    uid: uid.clone(),
                    password: pw,
                    wrapped,
                    tokens: Map::new(),
                }
            } else {
                if !valid(restore) {
                    return Err(error("INVALID_BACKUP"));
                }
                let from = self.backup.join(format!("{restore}.inkthread"));
                let e: Entry = serde_json::from_slice(&archive::read(&from, &file)?).map_err(io)?;
                verify(&e, p)?;
                let key = e.wrapped.as_ref().map(|k| k.unseal(p)).transpose()?;

                let mut db = Store::new(&file, key.as_ref().map(|k| k.as_str()), false)?;
                db.verify()?;
                db.reset_epoch()?;
                e
            };
            e.uid = uid;
            e.tokens.clear();
            self.accounts.insert(a.into(), e);
            if let Err(err) = self.save() {
                self.accounts.remove(a);
                return Err(err);
            }
        } else {
            verify(
                self.accounts.get(a).ok_or_else(|| error("ACCESS_DENIED"))?,
                p,
            )?;
        }
        self.unlock(a, p)?;
        let sid = secret();
        self.sessions.retain(|_, (_, until)| *until > now());
        self.sessions
            .insert(hash(sid.as_bytes()), (a.into(), now() + 43200));
        Ok(sid)
    }
    pub fn web(&self, sid: &str) -> Result<String> {
        let (alias, expires) = self
            .sessions
            .get(sid)
            .ok_or_else(|| error("LOGIN_REQUIRED"))?;
        if *expires <= now() {
            return Err(error("LOGIN_REQUIRED"));
        }
        Ok(alias.clone())
    }
    pub fn bearer(&self, t: &str) -> Result<(String, String)> {
        for (a, e) in &self.accounts {
            if let Some(x) = e.tokens.get(t)
                && (x.expires == 0 || x.expires > now())
            {
                return Ok((a.clone(), format!("mcp:{}:{}", x.name, &t[..12])));
            }
        }
        Err(error("ACCESS_DENIED"))
    }
    pub fn seq(&self, sid: &str) -> Option<u64> {
        self.opened
            .get(&self.web(sid).ok()?)
            .map(|s| s.engine.view.seq)
    }
    pub fn export(&self, sid: &str) -> Result<Vec<u8>> {
        let space = self
            .opened
            .get(&self.web(sid)?)
            .ok_or_else(|| error("WORKSPACE_LOCKED"))?;
        archive::readable(&space.engine)
    }
    pub fn asset(&self, sid: &str, key: &str) -> Result<Vec<u8>> {
        self.opened
            .get(&self.web(sid)?)
            .ok_or_else(|| error("WORKSPACE_LOCKED"))?
            .engine
            .repo
            .asset(key)
    }
    pub fn exec(&mut self, token: &str, tab: &str, is_mcp: bool, q: &V) -> Result<V> {
        let (a, source) = if is_mcp {
            self.bearer(token)?
        } else {
            (self.web(token)?, format!("web:{}", &token[..12]))
        };
        self.rate(token, 360)?;
        let owner = if is_mcp {
            token.to_owned()
        } else {
            format!("{token}/{tab}")
        };
        if q.get("workspace").is_some() {
            return Err(error("ACCESS_DENIED"));
        }
        let space = self
            .opened
            .get_mut(&a)
            .ok_or_else(|| error("WORKSPACE_LOCKED"))?;
        let e = self.accounts.get_mut(&a).unwrap();
        if is_mcp {
            let t = e.tokens.get_mut(token).unwrap();
            if now() - t.last >= 60 {
                t.last = now();
                write(&self.dir.join("access.json"), &self.accounts)?
            }
        } else {
            match strv(q, "type") {
                "logout" => {
                    self.sessions.remove(token);
                    space.engine.end(&owner);
                    return Ok(json!({}));
                }
                "lock" => {
                    if e.wrapped.is_none() {
                        return Err(error("NOT_ENCRYPTED"));
                    }
                    self.opened.remove(&a);
                    self.sessions.retain(|_, (x, _)| x != &a);
                    return Ok(json!({}));
                }
                "password" => {
                    verify(e, strv(q, "current"))?;
                    let p = strv(q, "password");
                    let pw = password(p)?;
                    let wrapped = space
                        .key
                        .as_ref()
                        .map(|k| Wrapped::seal(p, k))
                        .transpose()?;
                    e.password = pw;
                    e.wrapped = wrapped;
                    e.tokens.clear();
                    self.save()?;
                    self.sessions.retain(|_, (x, _)| x != &a);
                    self.opened.remove(&a);
                    if self.accounts[&a].wrapped.is_none() {
                        self.unlock(&a, "")?
                    }
                    return Ok(json!({}));
                }
                "token_create" => {
                    let plain = secret();
                    let name = strv(q, "name");
                    if name.is_empty() || name.len() > 64 {
                        return Err(error("INVALID_NAME"));
                    }
                    e.tokens.insert(
                        hash(plain.as_bytes()),
                        Token {
                            name: name.into(),
                            created: now(),
                            expires: q["expires"].as_u64().unwrap_or(0),
                            last: 0,
                        },
                    );
                    self.save()?;
                    return Ok(json!({"token":plain}));
                }
                "token_list" => {
                    return Ok(json!({"tokens":e.tokens,"encrypted":e.wrapped.is_some()}));
                }
                "token_revoke" => {
                    let k = strv(q, "id");
                    e.tokens.remove(k);
                    space.engine.end(k);
                    self.save()?;
                    return Ok(json!({}));
                }
                "backup" => {
                    let key = id();
                    let dir = self.backup.join(&key);
                    private_dir(&dir)?;
                    space.engine.repo.snapshot(
                        &dir.join("snapshot"),
                        space.key.as_ref().map(|k| k.as_str()),
                    )?;
                    let mut meta = e.clone();
                    meta.tokens.clear();
                    write(&dir.join("meta.json"), &meta)?;
                    archive::pack(&dir, &self.backup.join(format!("{key}.inkthread")))?;
                    fs::remove_file(dir.join("snapshot")).map_err(io)?;
                    fs::remove_file(dir.join("meta.json")).map_err(io)?;
                    fs::remove_dir(dir).map_err(io)?;
                    return Ok(json!({"backup":key}));
                }
                _ => {}
            }
        }
        let engine = &mut self.opened.get_mut(&a).unwrap().engine;
        engine.run(&owner, &source, now(), q)
    }
}
fn verify(e: &Entry, p: &str) -> Result<()> {
    Argon2::default()
        .verify_password(p.as_bytes(), &PasswordHash::new(&e.password).map_err(bad)?)
        .map_err(bad)
}
