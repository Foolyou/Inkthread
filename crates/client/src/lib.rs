mod continuation;
mod dispatch;
use inkthread_core::document::natural;
use inkthread_protocol::*;
use serde_json::{Value as V, json};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub struct Client {
    pub view: View,
    pub desk: String,
    pub rail: String,
    pub focus: String,
    pub search: String,
    pub backs: BTreeSet<String>,
    pub anchors: BTreeMap<String, String>,
    pub trail: Vec<(String, String, String)>,
    pub draft: Option<Draft>,
}
pub struct Draft {
    pub card: Card,
    pub lease: String,
    pub dirty: bool,
    pub pending: Option<V>,
}
impl Client {
    pub fn apply(&mut self, response: V) -> Result<()> {
        let mut v = json!(self.view);
        if let Some(snapshot) = response.get("snapshot") {
            v = snapshot.clone()
        } else if let Some(changes) = response["changes"].as_array() {
            for change in changes {
                if change["seq"].as_u64() != Some(v["seq"].as_u64().unwrap_or_default() + 1)
                    || change["epoch"] != v["epoch"]
                {
                    return Err(error("RESYNC"));
                }
                for (k, x) in change.as_object().ok_or_else(|| error("RESYNC"))? {
                    if k == "cards" {
                        for (id, c) in x.as_object().ok_or_else(|| error("RESYNC"))? {
                            if c.is_null() {
                                v[k].as_object_mut().unwrap().remove(id);
                            } else {
                                v[k][id] = c.clone()
                            }
                        }
                    } else {
                        v[k] = x.clone()
                    }
                }
            }
            if response["seq"] != v["seq"] {
                return Err(error("RESYNC"));
            }
        } else {
            v = response
        }
        let next: View = serde_json::from_value(v).map_err(|_| error("RESYNC"))?;
        if next.desks.is_empty() {
            return Err(error("RESYNC"));
        }
        self.view = next;
        if !self.view.desks.iter().any(|d| d.id == self.desk) {
            self.desk = self.view.desks[0].id.clone()
        }
        self.align();
        Ok(())
    }
    pub fn desk(&self) -> &Desk {
        self.view
            .desks
            .iter()
            .find(|d| d.id == self.desk)
            .unwrap_or(&self.view.desks[0])
    }
    pub fn deck(&self) -> Vec<String> {
        let b = &self.rail;
        let q = self.search.to_lowercase();
        let mut keys: Vec<_> = self
            .view
            .order
            .iter()
            .filter(|k| {
                let Ok(c) = self.view.live(k) else {
                    return false;
                };
                match b.as_str() {
                    "*" => {
                        let name = self
                            .view
                            .boxes
                            .iter()
                            .find(|x| x.id == c.box_id)
                            .map_or("", |x| x.name.as_str());
                        [name, &c.num, &c.front, &c.title, &c.back]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&q))
                    }
                    "@" => self.desk().p.contains_key(*k),
                    "_" => c.box_id.is_empty(),
                    _ => &c.box_id == b,
                }
            })
            .cloned()
            .collect();
        if self
            .view
            .boxes
            .iter()
            .any(|x| &x.id == b && x.sort == "number")
        {
            keys.sort_by(|a, b| natural(&self.view.cards[a].num, &self.view.cards[b].num))
        }
        keys
    }
    pub fn align(&mut self) {
        if self.rail.is_empty() {
            return;
        }
        let keys = self.deck();
        if !keys.contains(&self.focus) {
            self.focus = keys.first().cloned().unwrap_or_default()
        }
        self.anchors.insert(self.rail.clone(), self.focus.clone());
    }
    pub fn open(&mut self, b: &str, key: &str) {
        self.rail = b.into();
        self.focus = if key.is_empty() {
            self.anchors.get(b).cloned().unwrap_or_default()
        } else {
            key.into()
        };
        self.align()
    }
    pub fn begin(&mut self, key: &str) -> Result<()> {
        let card = self.view.live(key)?.clone();
        self.draft = Some(Draft {
            card,
            dirty: false,
            lease: String::new(),
            pending: None,
        });
        Ok(())
    }
    pub fn edit(&mut self, field: &str, value: &str) {
        if let Some(d) = self.draft.as_mut() {
            let s = match field {
                "front" => &mut d.card.front,
                "title" => &mut d.card.title,
                "num" => &mut d.card.num,
                "back" => &mut d.card.back,
                "box_id" => &mut d.card.box_id,
                _ => return,
            };
            if s != value {
                *s = value.into();
                d.dirty = true
            }
        }
    }
    pub fn save(&mut self, op: &str) -> Option<V> {
        let d = self.draft.as_mut()?;
        if d.pending.is_some() {
            return d.pending.clone();
        }
        if d.lease.is_empty() || !d.dirty {
            return None;
        }
        let c = &d.card;
        d.pending = Some(
            json!({"type":"card_update","id":c.id,"operation_id":op,"lease":d.lease,"base_revision":c.revision,"title":c.title,"front":c.front,"back":c.back,"num":c.num,"box_id":c.box_id,"continue":true}),
        );
        d.dirty = false;
        d.pending.clone()
    }
    pub fn ack(&mut self, r: &V) {
        if let Some(d) = self.draft.as_mut() {
            if r.get("error").is_some() {
                if r["error"] != "NETWORK" {
                    d.dirty = true;
                    d.pending = None
                }
                return;
            }
            d.card.revision = r["revision"].as_u64().unwrap_or(d.card.revision);
            d.pending = None;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_and_interleaved_input() {
        let mut c = Client::default();
        c.view.cards.insert(
            "c".into(),
            Card {
                id: "c".into(),
                ..Default::default()
            },
        );
        c.begin("c").unwrap();
        c.draft.as_mut().unwrap().lease = "lease".into();
        c.edit("front", "a");
        let q = c.save("one").unwrap();
        c.edit("front", "ab");
        c.ack(&error("NETWORK"));
        assert_eq!(q, c.save("retry").unwrap());
        c.ack(&json!({"revision":1}));
        assert_eq!(c.save("two").unwrap()["front"], "ab");
    }
}

#[cfg(test)]
mod portable {
    use super::*;
    #[test]
    fn native_session_replays_same_port_commands() {
        let mut app = Client::default();
        let mut v = View {
            epoch: "e".into(),
            ..Default::default()
        };
        v.desks.push(Desk {
            id: "d".into(),
            revision: 2,
            ..Default::default()
        });
        v.order.push("a".into());
        v.cards.insert(
            "a".into(),
            Card {
                id: "a".into(),
                revision: 7,
                ..Default::default()
            },
        );
        assert_eq!(app.pull(false)["type"], "snapshot");
        app.dispatch("sync", json!(v));
        app.dispatch("begin", json!({"id":"a"}));
        app.dispatch("lease", json!({"lease":"t"}));
        app.dispatch("input", json!({"field":"front","value":"draft"}));
        let cmd: V = serde_json::from_str(&app.dispatch("save", json!({"id":"write"}))).unwrap();
        assert_eq!(cmd["base_revision"], 7);
        assert_eq!(
            app.request("desk_place", "move", json!({"id":"a"}))["base_revision"],
            2
        );
        let mut remote = v.clone();
        remote.seq = 1;
        remote.cards.get_mut("a").unwrap().front = "other".into();
        app.apply(json!({"changes":[remote.changes(&v)],"seq":1}))
            .unwrap();
        assert_eq!(app.draft.as_ref().unwrap().card.front, "draft");
        assert!(app.apply(json!({"changes":[],"seq":3})).is_err());
        assert_eq!(app.pull(false)["since"], 1);
    }
}
