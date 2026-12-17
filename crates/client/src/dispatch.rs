//! Platform-neutral commands. Ports supply time, operation IDs and transport.
use super::*;

impl Client {
    pub fn pull(&self, full: bool) -> V {
        if full || self.view.epoch.is_empty() {
            json!({"type":"snapshot"})
        } else {
            json!({"type":"changes","epoch":self.view.epoch,"since":self.view.seq})
        }
    }
    pub fn request(&self, kind: &str, op: &str, mut payload: V) -> V {
        if !payload.is_object() {
            payload = json!({})
        }
        payload["type"] = json!(kind);

        if !op.is_empty() {
            payload["operation_id"] = json!(op);
        }
        if kind.starts_with("desk_") && !matches!(kind, "desk_create" | "desk_list" | "desk_read") {
            let d = self.desk();

            payload["desk_id"] = json!(d.id);

            payload["base_revision"] = json!(d.revision);
        }
        if matches!(kind, "settings" | "trash_empty") {
            payload["base_revision"] = json!(self.view.seq)
        }
        if let Some(k) = payload["id"].as_str().map(str::to_owned) {
            if matches!(kind, "box_update" | "box_delete" | "box_restore") {
                if let Some(b) = self.view.boxes.iter().find(|b| b.id == k) {
                    payload["base_revision"] = json!(b.revision)
                }
            } else if let Some(c) = self.view.cards.get(&k) {
                match kind {
                    "card_update" | "card_restore" | "card_delete" | "box_move" | "box_insert" => {
                        payload["base_revision"] = json!(c.revision)
                    }
                    "card_append" | "card_patch" => {
                        payload["base_revision"] = json!(
                            c.fields
                                .get(payload["field"].as_str().unwrap_or(""))
                                .copied()
                                .unwrap_or(0)
                        )
                    }
                    _ => {}
                }
            }
        }
        payload
    }
    pub fn dispatch(&mut self, kind: &str, q: V) -> String {
        let a = self;

        let get = |k: &str| q[k].as_str().unwrap_or_default();

        let key = get("id");

        match kind {

 "continuation" => return a.continuation(&q["sent"],key).unwrap_or_else(|e|e).to_string(),
 "pull" => return a.pull(q["full"]==true).to_string(),
 "request" => return a.request(get("type"),get("operation_id"),q["payload"].clone()).to_string(),
 "session" => return json!({"anchors":a.anchors,"desk":a.desk,"backs":a.backs}).to_string(),
 "resume" => {if let Some(d)=q["desk"].as_str().filter(|id|a.view.desks.iter().any(|d|d.id==*id)){a.desk=d.into()}
 a.anchors=serde_json::from_value(q["anchors"].clone()).unwrap_or_default();

 a.backs=serde_json::from_value(q["backs"].clone()).unwrap_or_default();
},
 "sync" => if a.apply(q).is_err(){return "resync".into()},
 "state" => return json!({"view":a.view,"rail":a.rail,"desk":a.desk,"focus":a.focus,"deck":a.deck()}).to_string(),
 "open" => a.open(get("box"),key),
 "search" => {a.search=get("value").into();
a.open("*","")},
 "turn" => {let keys=a.deck();
if !keys.is_empty(){let i=keys.iter().position(|k|k==&a.focus).unwrap_or(0);

 let pos=q["index"].as_u64().map_or_else(||i.saturating_add_signed(q["delta"].as_i64().unwrap_or(0) as isize),|n|n as usize);

 a.focus=keys[pos.min(keys.len()-1)].clone();
a.align()}},
 "desk" => {a.desk=key.into();
a.rail.clear();
a.trail.clear()},
 "jump" => {a.focus=key.into();
a.align()},
 "goto" => if let Ok(c)=a.view.live(key){let b=if c.box_id.is_empty(){"_".into()}else{c.box_id.clone()};
a.trail.push((a.rail.clone(),a.focus.clone(),a.search.clone()));
a.open(&b,key)},
 "return" => if let Some((b,k,q))=a.trail.pop(){a.search=q;
a.open(&b,&k)},
 "back" => if !a.backs.remove(key){a.backs.insert(key.into());
},
 "begin" => {let _=a.begin(key);
},
 "lease" => if let Some(d)=a.draft.as_mut(){d.lease=get("lease").into()},
 "input" => a.edit(get("field"),get("value")),
 "save" => return json!(a.save(key)).to_string(),
 "ack" => a.ack(&q),
 "dirty" => return a.draft.as_ref().is_some_and(|d|d.dirty||d.pending.is_some()).to_string(),
 "copy" => if let Some(d)=&a.draft{return json!({"title":d.card.title,"front":d.card.front,"back":d.card.back,"num":d.card.num,"box_id":d.card.box_id}).to_string()},
 "end" => a.draft=None,
 _ => {}
 }
        String::new()
    }
}
