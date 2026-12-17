use inkthread_core::document::{self, Limit};
use inkthread_protocol::*;
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use uuid::Uuid;
mod import;
pub fn id() -> String {
    Uuid::new_v4().simple().to_string()
}
pub fn hash(s: &[u8]) -> String {
    format!("{:x}", Sha256::digest(s))
}
pub fn strv<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn need<'a>(v: &'a V, k: &str) -> Result<&'a str> {
    let s = strv(v, k);
    if s.is_empty() {
        Err(json!({"error":"REQUIRED","field":k}))
    } else {
        Ok(s)
    }
}
pub fn initial() -> View {
    let mut v = View {
        epoch: id(),
        ..Default::default()
    };
    for name in ["闪念", "文献", "永久", "索引"] {
        v.boxes.push(BoxInfo {
            id: id(),
            name: name.into(),
            ..Default::default()
        })
    }
    let c = Card {
        id: id(),
        ..Default::default()
    };
    v.order.push(c.id.clone());
    v.desks.push(Desk {
        id: id(),
        name: "我的桌面".into(),
        p: Map::from([(c.id.clone(), vec![72., 68.])]),
        ..Default::default()
    });
    v.cards.insert(c.id.clone(), c);
    v
}
pub struct Commit<'a> {
    pub op: &'a str,
    pub digest: &'a str,
    pub source: &'a str,
    pub time: u64,
    pub kind: &'a str,
    pub receipt: &'a V,
    pub assets: Map<String, Vec<u8>>,
    pub purge: bool,
}
pub trait Repository {
    fn load(&self) -> Result<View>;
    fn receipt(&self, op: &str, digest: &str) -> Result<Option<V>>;
    fn history(&self, key: &str, rev: Option<u64>, offset: usize) -> Result<Vec<V>>;
    fn changes(&self, since: u64) -> Result<Vec<V>>;
    fn asset(&self, key: &str) -> Result<Vec<u8>>;
    fn commit(&mut self, old: &View, new: &View, c: Commit) -> Result<()>;
}
struct Lease {
    owner: String,
    token: String,
    expires: u64,
}
pub struct Engine<R> {
    pub repo: R,
    pub view: View,
    leases: Map<String, Lease>,
}
fn check_rev(q: &V, rev: u64) -> Result<()> {
    if q["base_revision"].as_u64() != Some(rev) {
        return Err(json!({"error":"VERSION_CONFLICT","revision":rev}));
    }
    Ok(())
}
fn move_card(v: &mut View, key: &str, b: &str, anchor: &str, before: bool) -> Result<()> {
    if !b.is_empty() && !v.boxes.iter().any(|x| x.id == b && !x.deleted) {
        return Err(error("BOX_NOT_FOUND"));
    }
    v.order.retain(|x| x != key);
    let pos = if anchor.is_empty() {
        v.order.len()
    } else {
        v.order
            .iter()
            .position(|x| x == anchor && v.live(x).is_ok_and(|c| c.box_id == b))
            .ok_or_else(|| error("INVALID_ANCHOR"))?
            + usize::from(!before)
    };
    v.order.insert(pos, key.into());
    v.cards
        .get_mut(key)
        .ok_or_else(|| error("NOT_FOUND"))?
        .box_id = b.into();
    Ok(())
}
fn refresh(v: &View, c: &mut Card, allow_missing: bool) -> Result<()> {
    c.links = document::references(&c.front);
    c.links.extend(document::references(&c.back));
    c.links.sort();
    c.links.dedup();
    c.labels.retain(|id, _| c.links.contains(id));
    for k in &c.links {
        if !c.labels.contains_key(k) {
            let label = if k == &c.id {
                c.label()
            } else if let Ok(x) = v.live(k) {
                x.label()
            } else if allow_missing {
                "已删除".into()
            } else {
                return Err(error("INVALID_REFERENCE"));
            };
            c.labels.insert(k.clone(), label);
        }
    }
    Ok(())
}
fn split(v: &mut View, key: &str, allow: bool) -> Result<Vec<String>> {
    let mut card = v.live(key)?.clone();
    refresh(v, &mut card, false)?;
    let mut extra = vec![];
    for back in [false, true] {
        let (title, text, cap) = if back {
            ("", &card.back, v.settings.back)
        } else {
            (card.title.as_str(), &card.front, v.settings.front)
        };
        let parts=document::plan(title,text,&card.labels,cap,allow).map_err(|e|match e{
 Limit::Exceeded{used,limit}=>json!({"error":"CAPACITY_EXCEEDED","used":used,"limit":limit,"remaining":limit.saturating_sub(used)}),
 Limit::Object{used,limit}=>json!({"error":"OBJECT_TOO_LARGE","used":used,"limit":limit})})?;
        if parts.len() > 256 {
            return Err(error("TOO_MANY_CARDS"));
        }
        for part in &parts[1..] {
            let mut c = Card {
                id: id(),
                box_id: card.box_id.clone(),
                labels: card.labels.clone(),
                ..Default::default()
            };
            if back {
                c.back = (*part).into()
            } else {
                c.front = (*part).into()
            }
            refresh(v, &mut c, false)?;
            extra.push(c);
        }
        let first = parts[0].to_string();
        if back {
            card.back = first
        } else {
            card.front = first
        }
    }
    refresh(v, &mut card, false)?;
    card.over = false;
    let ids: Vec<_> = extra.iter().map(|c| c.id.clone()).collect();
    let mut anchor = key.to_string();
    v.cards.insert(anchor.clone(), card);
    for (i, c) in extra.into_iter().enumerate() {
        let k = c.id.clone();
        let b = c.box_id.clone();
        v.cards.get_mut(&anchor).unwrap().next.push(k.clone());
        v.cards.insert(k.clone(), c);
        move_card(v, &k, &b, &anchor, false)?;
        for d in &mut v.desks {
            if let Some(p) = d.p.get(key) {
                let point = vec![p[0] + 450. * (i + 1) as f64, p[1]];
                d.p.insert(k.clone(), point);
            }
        }
        anchor = k;
    }
    Ok(ids)
}
impl<R: Repository> Engine<R> {
    pub fn open(repo: R) -> Result<Self> {
        let view = repo.load()?;
        Ok(Self {
            repo,
            view,
            leases: Map::new(),
        })
    }
    pub fn end(&mut self, owner: &str) {
        self.leases.retain(|_, l| l.owner != owner)
    }
    pub fn run(&mut self, owner: &str, source: &str, now: u64, q: &V) -> Result<V> {
        let kind = need(q, "type")?;
        let key = strv(q, "id");
        if q.get("schema_version").is_some() && q["schema_version"] != 1 {
            return Err(error("UNSUPPORTED_SCHEMA"));
        }
        let v = &self.view;
        let offset = q["offset"].as_u64().unwrap_or(0) as usize;
        let limit = q["limit"].as_u64().unwrap_or(30).clamp(1, 100) as usize;
        self.leases.retain(|_, l| l.expires > now);
        match kind {
            "snapshot" => return Ok(json!(v)),
            "changes" => {
                let since = q["since"].as_u64().unwrap_or(0);
                return if strv(q, "epoch") != v.epoch || since > v.seq || v.seq - since > 100 {
                    Ok(json!({"snapshot":v}))
                } else {
                    Ok(json!({"changes":self.repo.changes(since)?,"seq":v.seq}))
                };
            }
            "box_list" => {
                return Ok(json!(
                    v.boxes.iter().filter(|b| !b.deleted).collect::<Vec<_>>()
                ));
            }
            "desk_list" => return Ok(json!(v.desks)),
            "desk_read" => {
                return v
                    .desks
                    .iter()
                    .find(|d| d.id == key)
                    .map(|d| json!(d))
                    .ok_or_else(|| error("NOT_FOUND"));
            }
            "card_read" => return Ok(json!(v.live(key)?)),
            "card_history" => return Ok(json!(self.repo.history(key, None, offset)?)),
            "card_references" => {
                return Ok(
                    json!({"out":v.live(key)?.links,"in":v.related(key),"next":v.live(key)?.next}),
                );
            }
            "card_search" | "box_browse" | "card_neighbors" => {
                let b = if kind == "card_neighbors" {
                    &v.live(key)?.box_id
                } else {
                    strv(q, "box_id")
                };
                let search = strv(q, "query").to_lowercase();
                let mut cards: Vec<_> = v
                    .order
                    .iter()
                    .filter_map(|k| v.live(k).ok())
                    .filter(|c| {
                        if kind != "card_search" {
                            return c.box_id == b;
                        }
                        let name = v
                            .boxes
                            .iter()
                            .find(|x| x.id == c.box_id)
                            .map_or("", |x| &x.name);
                        [name, &c.num, &c.title, &c.front, &c.back]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&search))
                    })
                    .collect();
                if v.boxes.iter().any(|x| x.id == b && x.sort == "number") {
                    cards.sort_by(|a, b| document::natural(&a.num, &b.num))
                }
                let start = if key.is_empty() {
                    offset
                } else {
                    cards
                        .iter()
                        .position(|c| c.id == key)
                        .ok_or_else(|| error("INVALID_ANCHOR"))?
                        .saturating_sub(limit / 2)
                };
                let items = cards
                    .iter()
                    .skip(start)
                    .take(limit)
                    .map(|c| {
                        if kind == "card_search" && q["full"] != true {
                            json!({"id":c.id,"title":c.label(),"num":c.num,"revision":c.revision})
                        } else {
                            json!(c)
                        }
                    })
                    .collect::<Vec<_>>();
                return Ok(json!({"items":items,"total":cards.len(),"offset":start}));
            }
            "lease_acquire" | "lease_renew" | "lease_release" => {
                v.live(key)?;
                if let Some(l) = self.leases.get_mut(key) {
                    if kind == "lease_acquire" && l.owner != owner {
                        return Err(error("LEASE_BUSY"));
                    }
                    if l.owner != owner || kind != "lease_acquire" && strv(q, "lease") != l.token {
                        return Err(error("LEASE_LOST"));
                    }
                    if kind == "lease_release" {
                        self.leases.remove(key);
                        return Ok(json!({"released":true}));
                    }
                    l.expires = now + 60;
                } else if kind == "lease_acquire" {
                    self.leases.insert(
                        key.into(),
                        Lease {
                            owner: owner.into(),
                            token: id(),
                            expires: now + 60,
                        },
                    );
                } else {
                    return Err(error("LEASE_LOST"));
                }
                return Ok(
                    json!({"lease":self.leases[key].token,"expires":now+60,"revision":v.cards[key].revision}),
                );
            }
            _ => {}
        }
        let op = need(q, "operation_id")?;
        if op.len() > 128 {
            return Err(error("INVALID_OPERATION_ID"));
        }
        let digest = hash(
            json!([if kind == "import" { "legacy" } else { source }, q])
                .to_string()
                .as_bytes(),
        );
        if let Some(reply) = self.repo.receipt(op, &digest)? {
            return Ok(reply);
        }
        if let Some(p) = q.get("preconditions") {
            for x in p.as_array().ok_or_else(|| error("INVALID_CONDITION"))? {
                let id = need(x, "card_id")?;
                let revision = v.live(id).ok().map(|c| c.revision);
                if revision.is_none() || revision != x["revision"].as_u64() {
                    return Err(json!({"error":"PRECONDITION_FAILED","id":id,"revision":revision}));
                }
            }
        }
        let lock = |target: &str| -> Result<()> {
            let token = if key == target { strv(q, "lease") } else { "" };
            if let Some(l) = self.leases.get(target) {
                if l.owner != owner || token != l.token {
                    return Err(error(if token.is_empty() {
                        "LEASE_BUSY"
                    } else {
                        "LEASE_LOST"
                    }));
                }
            } else if !token.is_empty() {
                return Err(error("LEASE_LOST"));
            }
            Ok(())
        };
        let mut next = v.clone();
        let mut result = key.to_string();
        let mut more = vec![];
        let mut assets = Map::new();
        let b = strv(q, "box_id");
        match kind {
            "card_create" | "card_update" | "card_append" | "card_patch" | "card_delete"
            | "card_restore" | "box_insert" | "box_move" => {
                let create = kind == "card_create";
                if create {
                    result = id();
                    next.cards.insert(
                        result.clone(),
                        Card {
                            id: result.clone(),
                            ..Default::default()
                        },
                    );
                } else {
                    lock(key)?;
                    let c = v.cards.get(key).ok_or_else(|| error("NOT_FOUND"))?;
                    if !c.deleted.is_empty() && kind != "card_restore" {
                        return Err(error("DELETED"));
                    }
                    let field = strv(q, "field");
                    check_rev(
                        q,
                        if !field.is_empty()
                            && matches!(kind, "card_append" | "card_patch" | "card_update")
                        {
                            *c.fields.get(field).unwrap_or(&0)
                        } else {
                            c.revision
                        },
                    )?;
                }
                let c = next.cards.get_mut(&result).unwrap();
                match kind {
                    "card_delete" => c.deleted = id(),
                    "card_restore" => {
                        if let Some(rev) = q["revision"].as_u64() {
                            let h = self.repo.history(key, Some(rev), 0)?;
                            *c = serde_json::from_value(
                                h.first().ok_or_else(|| error("NOT_FOUND"))?["card"].clone(),
                            )
                            .map_err(|_| error("INVALID_HISTORY"))?;
                            c.revision = v.cards[key].revision;
                            c.fields = v.cards[key].fields.clone();
                        }
                        c.deleted.clear();
                        if !v.boxes.iter().any(|x| x.id == c.box_id && !x.deleted) {
                            c.box_id.clear()
                        }
                    }
                    "box_insert" | "box_move" => {
                        move_card(&mut next, key, b, strv(q, "anchor"), q["before"] == true)?
                    }
                    _ => {
                        if !strv(q, "field").is_empty()
                            || matches!(kind, "card_append" | "card_patch")
                        {
                            let t = match need(q, "field")? {
                                "front" => &mut c.front,
                                "back" => &mut c.back,
                                "title" => &mut c.title,
                                "num" => &mut c.num,
                                _ => return Err(error("INVALID_FIELD")),
                            };
                            let text = q["text"].as_str().ok_or_else(|| error("INVALID_TEXT"))?;
                            match kind {
                                "card_append" => t.push_str(text),
                                "card_patch" => {
                                    let old = need(q, "old_text")?;
                                    if t.find(old).is_none() || t.find(old) != t.rfind(old) {
                                        return Err(error("PATCH_AMBIGUOUS"));
                                    }
                                    *t = t.replacen(old, text, 1)
                                }
                                _ => *t = text.into(),
                            }
                        } else {
                            for (name, s) in [
                                ("title", &mut c.title),
                                ("num", &mut c.num),
                                ("front", &mut c.front),
                                ("back", &mut c.back),
                            ] {
                                if let Some(text) = q[name].as_str() {
                                    *s = text.to_string()
                                }
                            }
                        }
                        if create || q.get("box_id").is_some() && b != c.box_id {
                            move_card(
                                &mut next,
                                &result,
                                b,
                                strv(q, "anchor"),
                                q["before"] == true,
                            )?
                        }
                        if create && !strv(q, "desk_id").is_empty() {
                            place(&mut next, q, &result)?
                        }
                        more = split(&mut next, &result, q["continue"] == true)?;
                        for k in std::iter::once(&result).chain(&more) {
                            let c = &next.cards[k];
                            for a in document::assets(&c.front)
                                .into_iter()
                                .chain(document::assets(&c.back))
                            {
                                self.repo.asset(&a)?;
                            }
                        }
                    }
                }
            }
            "box_create" => {
                result = id();
                next.boxes.push(BoxInfo {
                    id: result.clone(),
                    name: need(q, "name")?.into(),
                    ..Default::default()
                })
            }
            "box_update" | "box_delete" | "box_restore" => {
                let x = next
                    .boxes
                    .iter_mut()
                    .find(|x| x.id == key)
                    .ok_or_else(|| error("NOT_FOUND"))?;
                check_rev(q, x.revision)?;
                if x.deleted != (kind == "box_restore") {
                    return Err(error("DELETED"));
                }
                if kind == "box_update" {
                    if q.get("name").is_some() {
                        x.name = need(q, "name")?.into()
                    }
                    if q.get("sort").is_some() {
                        x.sort = strv(q, "sort").into()
                    }
                } else {
                    x.deleted = kind == "box_delete";
                    for c in next.cards.values_mut().filter(|c| c.box_id == key) {
                        if x.deleted && c.deleted.is_empty() {
                            lock(&c.id)?;
                            if q["group"] == true {
                                c.deleted = key.into()
                            } else {
                                c.box_id.clear()
                            }
                        } else if !x.deleted && c.deleted == key {
                            lock(&c.id)?;
                            c.deleted.clear()
                        }
                    }
                }
            }
            "desk_create" => {
                result = id();
                next.desks.push(Desk {
                    id: result.clone(),
                    name: need(q, "name")?.into(),
                    ..Default::default()
                })
            }
            "desk_place" | "desk_connect" | "desk_remove" | "desk_delete" | "desk_update" => {
                let d = next
                    .desks
                    .iter_mut()
                    .find(|d| d.id == strv(q, "desk_id"))
                    .ok_or_else(|| error("NOT_FOUND"))?;
                check_rev(q, d.revision)?;
                match kind {
                    "desk_update" => d.name = need(q, "name")?.into(),
                    "desk_delete" => {
                        if next.desks.len() < 2 {
                            return Err(error("LAST_DESK"));
                        }
                        next.desks.retain(|x| x.id != strv(q, "desk_id"))
                    }
                    "desk_place" => {
                        v.live(key)?;
                        place(&mut next, q, key)?
                    }
                    _ => {
                        let other = strv(q, "other");
                        if !other.is_empty() {
                            if key == other || !d.p.contains_key(key) || !d.p.contains_key(other) {
                                return Err(error("INVALID_EDGE"));
                            }
                            d.edges.retain(|[a, b]| {
                                !(a == key && b == other || b == key && a == other)
                            });
                            if kind == "desk_connect" {
                                d.edges.push([key.into(), other.into()])
                            }
                        } else if kind == "desk_remove" {
                            d.p.remove(key);
                            d.edges.retain(|e| !e.contains(&key.to_string()))
                        } else {
                            return Err(error("INVALID_EDGE"));
                        }
                    }
                }
            }
            "settings" => {
                check_rev(q, v.seq)?;
                next.settings = serde_json::from_value(q["settings"].clone())
                    .map_err(|_| error("INVALID_SETTINGS"))?;
                for c in next.cards.values_mut() {
                    c.over =
                        document::plan(&c.title, &c.front, &c.labels, next.settings.front, false)
                            .is_err()
                            || document::plan("", &c.back, &c.labels, next.settings.back, false)
                                .is_err()
                }
            }
            "trash_empty" => {
                check_rev(q, v.seq)?;
                if q["confirm"] != true {
                    return Err(error("CONFIRM"));
                }
                next.epoch = id();
                next.cards.retain(|_, c| c.deleted.is_empty());
                next.boxes.retain(|x| !x.deleted);
                next.order.retain(|k| next.cards.contains_key(k));
                for d in &mut next.desks {
                    d.p.retain(|k, _| next.cards.contains_key(k));
                    d.edges.retain(|e| e.iter().all(|k| d.p.contains_key(k)))
                }
            }
            "import" => {
                if v.seq != 0 {
                    return Err(error("NOT_EMPTY"));
                }
                next = import::legacy(&q["data"], &mut assets)?;
                next.epoch = v.epoch.clone()
            }
            "asset_put" => {
                use base64::Engine;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(need(q, "data")?)
                    .map_err(|_| error("INVALID_ASSET"))?;
                result = hash(&bytes);
                assets.insert(result.clone(), bytes);
            }
            _ => return Err(error("UNKNOWN_COMMAND")),
        }
        let changed = next != *v || !assets.is_empty();
        if changed {
            next.seq += 1;
        }
        for (k, c) in &mut next.cards {
            let old = v.cards.get(k);
            if Some(&*c) != old {
                c.revision += 1;
                for (f, new, prev) in [
                    ("title", &c.title, old.map(|c| &c.title)),
                    ("num", &c.num, old.map(|c| &c.num)),
                    ("front", &c.front, old.map(|c| &c.front)),
                    ("back", &c.back, old.map(|c| &c.back)),
                    ("box_id", &c.box_id, old.map(|c| &c.box_id)),
                ] {
                    if Some(new) != prev {
                        *c.fields.entry(f.into()).or_default() += 1
                    }
                }
            }
        }
        for d in &mut next.desks {
            if !v.desks.contains(d) {
                d.revision += 1
            }
        }
        for x in &mut next.boxes {
            if !v.boxes.contains(x) {
                x.revision += 1
            }
        }
        let receipt = json!({"id":result,"seq":next.seq,"revision":next.cards.get(&result).map(|c|c.revision),"continuations":more});
        self.repo.commit(
            v,
            &next,
            Commit {
                op,
                digest: &digest,
                source,
                time: now,
                kind,
                receipt: &receipt,
                assets,
                purge: kind == "trash_empty",
            },
        )?;
        self.view = next;
        Ok(receipt)
    }
}
fn place(v: &mut View, q: &V, key: &str) -> Result<()> {
    let d = v
        .desks
        .iter_mut()
        .find(|d| d.id == strv(q, "desk_id"))
        .ok_or_else(|| error("NOT_FOUND"))?;
    let p = vec![
        q["x"].as_f64().unwrap_or(64.),
        q["y"].as_f64().unwrap_or(64.),
        q["angle"].as_f64().unwrap_or(0.),
        q["z"].as_f64().unwrap_or(1.),
    ];
    if p.iter().any(|n| n.abs() > 1e7) {
        return Err(error("POSITION"));
    }
    d.p.insert(key.into(), p);
    Ok(())
}
