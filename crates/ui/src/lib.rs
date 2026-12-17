use inkthread_client::Client;

use inkthread_protocol::{Card, View};
use nsh_base::rich_editor::{
    extensions::starter,
    formats::{DocFormat, MarkdownFormat},
    model::Node,
};
use regex::Regex;
use serde_json::Value as V;
use std::{cell::RefCell, sync::LazyLock};
use wasm_bindgen::prelude::*;
thread_local! {static APP:RefCell<Client>=RefCell::default();}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn btn(a: &str, k: &str, t: &str) -> String {
    format!(
        r#"<button data-a="{}" data-k="{}">{}</button>"#,
        esc(a),
        esc(k),
        esc(t)
    )
}
fn link(url: &str, label: &str) -> String {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return esc(label);
    }
    format!(
        r#"<a rel="noreferrer noopener" target="_blank" href="{}">{}</a>"#,
        esc(url),
        esc(label)
    )
}
fn inline(s: &str, v: &View) -> String {
    static TOK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[\[([a-zA-Z0-9_-]{1,96})\]\]|https?://[^\s<>，。！？]+|\$([^$\n]+)\$")
            .unwrap()
    });
    let mut out = String::new();
    let mut pos = 0;
    for cap in TOK.captures_iter(s) {
        let m = cap.get(0).unwrap();
        out += &esc(&s[pos..m.start()]);
        let el = if let Some(k) = cap.get(1) {
            let id = k.as_str();
            let label = v
                .live(id)
                .map(Card::label)
                .unwrap_or_else(|_| "已删除".into());
            btn("goto", id, &label)
        } else if let Some(eq) = cap.get(2) {
            let x = eq.as_str();
            if x.len() < 300
                && x.chars()
                    .all(|c| c.is_alphanumeric() || " \\+-*/=^_{}(),.".contains(c))
                && !x.contains("\\href")
            {
                latex2mathml::latex_to_mathml(x, latex2mathml::DisplayStyle::Inline)
                    .unwrap_or_else(|_| esc(x))
            } else {
                esc(x)
            }
        } else {
            link(m.as_str(), "链接 ↗")
        };
        out += &format!(
            r#"<span contenteditable="false" data-md="{}">{}</span>"#,
            esc(m.as_str()),
            el
        );
        pos = m.end()
    }
    out + &esc(&s[pos..])
}
fn render(n: &Node, v: &View) -> String {
    let name = n.ty().name();
    if name == "codeBlock" {
        return format!("<pre>{}</pre>", esc(&n.text_content()));
    }
    if name == "hardBreak" {
        return "<br>".into();
    }
    if name == "image" {
        let src = n.attrs().get("src").and_then(V::as_str).unwrap_or_default();
        if let Some(id) = src.strip_prefix("asset:")
            && id.len() == 64
            && id.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return format!(
                r#"<span contenteditable="false" data-md="![](asset:{id})"><img alt="插图" src="/asset/{id}"></span>"#
            );
        }
        return esc(src);
    }
    if let Some(t) = n.text() {
        let mut html = if n.marks().iter().any(|m| m.ty().name() == "code") {
            esc(t)
        } else {
            inline(t, v)
        };
        for mark in n.marks() {
            html = match mark.ty().name() {
                "bold" | "strong" => format!("<strong>{html}</strong>"),
                "italic" | "em" => format!("<em>{html}</em>"),
                "code" => format!("<code>{html}</code>"),
                "link" => link(
                    mark.attrs()
                        .get("href")
                        .and_then(V::as_str)
                        .unwrap_or_default(),
                    t,
                ),
                _ => html,
            }
        }
        return html;
    }
    let mut out = String::new();
    for i in 0..n.child_count() {
        out += &render(n.child(i), v)
    }
    let tag = match name {
        "paragraph" => "p",
        "bulletList" => "ul",
        "orderedList" => "ol",
        "listItem" => "li",
        "blockquote" => "blockquote",
        "heading" => "h3",
        _ => return out,
    };
    format!("<{tag}>{out}</{tag}>")
}
fn md(s: &str, v: &View) -> String {
    if s.is_empty() {
        return String::new();
    }
    if !s.contains(['*', '#', '>', '`', '[', '_', '-', '\n']) {
        return inline(s, v);
    }
    MarkdownFormat::default()
        .parse(&starter::schema(), s)
        .map(|doc| render(&doc, v))
        .unwrap_or_else(|_| esc(s))
}
fn card(app: &Client, c: &Card, style: &str) -> String {
    let v = &app.view;
    let k = &c.id;
    let mut options = String::from("<option value=''>未归档</option>");
    for b in v.boxes.iter().filter(|x| !x.deleted) {
        options += &format!(
            "<option value='{}' {}>{}</option>",
            esc(&b.id),
            if b.id == c.box_id { "selected" } else { "" },
            esc(&b.name)
        )
    }
    let mut related = String::new();
    for id in v.related(k) {
        if let Ok(x) = v.live(&id) {
            related += &btn("goto", &id, &format!("↩ {}", x.label()))
        }
    }
    let back = app.backs.contains(k);
    let field = |which: &str, s: &str, tip: &str, fixed: bool| {
        format!(
            r#"<div class="body {}" data-field="{which}" contenteditable="true" role="textbox" aria-label="{tip}" data-tip="{tip}">{}</div>"#,
            if fixed { "fixed" } else { "" },
            md(s, v)
        )
    };
    let art = match c.art.as_str() {
        "mount" => r#"<img class="figure" src="/mount.svg" alt="远山">"#,
        "venn" => r#"<img class="figure" src="/venn.svg" alt="交集">"#,
        "leaf" => r#"<img class="figure" src="/leaf.svg" alt="叶片">"#,
        _ => "",
    };
    format!(
        r#"<article data-id="{k}" style="{style}">
 <header class="handle"><input data-field="num" placeholder="编号" aria-label="编号" value="{}"><span>⠿</span><select data-field="box_id" aria-label="归档">{options}</select>{}</header>
 <div class="sheet"><div class="title" data-field="title" contenteditable="plaintext-only" data-tip="标题" role="textbox" aria-label="标题">{}</div>
 {art}{}{}{}
 </div><footer>{}<small>{}</small>{}{}</footer><div class="related">{related}</div></article>"#,
        esc(&c.num),
        btn("menu", k, "•••"),
        esc(&c.title),
        field(
            "front",
            &c.front,
            "在这里写下想法…",
            v.settings.scroll_front
        ),
        if back { "<hr>" } else { "" },
        if back {
            field("back", &c.back, "补充材料与批注…", v.settings.scroll_back)
        } else {
            String::new()
        },
        btn(
            "back",
            k,
            if back {
                "收起背面 ↑"
            } else {
                "背面 ↓"
            }
        ),
        if c.over { "待整理" } else { "" },
        btn("cite", k, "引用"),
        btn("history", k, "历史")
    )
}
fn draw(a: &Client) -> String {
    let v = &a.view;
    let d = a.desk();
    let mut tabs = String::new();
    for b in v.boxes.iter().filter(|x| !x.deleted) {
        tabs += &btn("box", &b.id, &b.name)
    }
    tabs += &btn("box", "_", "未归档");
    tabs += &btn("newbox", "", "+");
    let mut papers = String::new();
    let mut lines = String::new();
    for [x, y] in &d.edges {
        if let (Some(a), Some(b)) = (d.p.get(x), d.p.get(y))
            && v.live(x).is_ok()
            && v.live(y).is_ok()
        {
            lines += &format!(
                "<line x1='{}' y1='{}' x2='{}' y2='{}'/>",
                a[0] + 202.,
                a[1] + 112.,
                b[0] + 202.,
                b[1] + 112.
            )
        }
    }
    for (id, p) in &d.p {
        if let Ok(c) = v.live(id) {
            papers += &card(
                a,
                c,
                &format!(
                    "left:{}px;top:{}px;rotate:{}deg;z-index:{}",
                    p[0],
                    p[1],
                    p.get(2).unwrap_or(&0.),
                    p.get(3).unwrap_or(&1.)
                ),
            )
        }
    }
    let mut rail = String::new();
    if !a.rail.is_empty() {
        let keys = a.deck();
        let n = keys.len();
        let i = keys.iter().position(|k| k == &a.focus).unwrap_or(0);
        let name = if a.rail == "*" {
            "搜索"
        } else if a.rail == "@" {
            "桌面"
        } else {
            v.boxes
                .iter()
                .find(|x| x.id == a.rail)
                .map_or("未归档", |x| x.name.as_str())
        };
        let mut cards = String::new();
        for j in i.saturating_sub(2)..(i + 3).min(n) {
            let c = &v.cards[&keys[j]];
            if j == i {
                cards += &card(a, c, "")
            } else {
                let side = if j < i { -1 } else { 1 };
                let delta = i.abs_diff(j);
                cards += &format!(
                    "<button class='wing' data-a='jump' data-k='{}' style='--side:{side};--depth:{delta};z-index:{}'><b>{}</b><span>{}</span></button>",
                    c.id,
                    4 - delta,
                    esc(&c.num),
                    esc(&c.label())
                )
            }
        }
        if n == 0 {
            cards = btn("new", "", "＋ 写第一张卡片")
        }
        rail = format!(
            r#"<section id="rail"><div class="bar">{}<b>{}</b>{}{}{}{}<span>{} / {n}</span>{}{}</div>
 <div id="reader">{cards}</div><input aria-label="快速翻阅" type="range" min="0" max="{}" value="{i}" id="strip"><div id="split"></div></section>"#,
            if a.trail.is_empty() {
                String::new()
            } else {
                btn("return", "", "返回")
            },
            esc(name),
            btn("boxmenu", &a.rail, "···"),
            btn("take", &a.focus, "取到桌面"),
            btn("turn", "-1", "←"),
            btn("turn", "1", "→"),
            (i + 1).min(n),
            btn("new", "", "＋"),
            btn("close", "", "×"),
            n.saturating_sub(1)
        );
    }
    format!(
        r#"<nav><strong>伏线</strong><div class="tabs">{tabs}</div>{}{}{}{}</nav>{rail}<main><div id="plane"><svg>{lines}</svg>{papers}</div></main>
 <aside>{}{}{}{}{}{}{}{}{}</aside>"#,
        btn("search", "", "搜索"),
        btn("new", "", "＋ 新卡片"),
        btn("settings", "", "设置"),
        btn("logout", "", "退出"),
        btn("boxes", "", "卡片盒"),
        btn("new", "", "＋ 新卡片"),
        btn("overview", "", "桌面"),
        btn("desks", "", &d.name),
        btn("zoom", "-1", "−"),
        btn("zoom", "1", "＋"),
        btn("home", "", "归位"),
        btn("search", "", "搜索"),
        btn("settings", "", "设置")
    )
}
#[wasm_bindgen]
pub fn action(kind: &str, arg: &str) -> String {
    APP.with(|cell| {
        let client = &mut *cell.borrow_mut();
        if kind == "render" {
            return draw(client);
        }
        client.dispatch(kind, serde_json::from_str(arg).unwrap_or_default())
    })
}
