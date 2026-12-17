//! Reconcile the editor buffer with a committed split before changing focus.
use super::*;
impl Client {
    pub fn continuation(&self, sent: &V, last: &str) -> Result<V> {
        let d = self.draft.as_ref().ok_or_else(|| error("NO_DRAFT"))?;
        let target = self.view.live(last)?;
        let conflict = || error("SPLIT_CHANGED");
        let mut patch = V::Null;
        for (name, current) in [
            ("front", &d.card.front),
            ("back", &d.card.back),
            ("title", &d.card.title),
            ("box_id", &d.card.box_id),
            ("num", &d.card.num),
        ] {
            let original = sent[name].as_str().ok_or_else(conflict)?;
            if current == original {
                continue;
            }
            let suffix = current.strip_prefix(original).ok_or_else(conflict)?;
            let tail = match name {
                "front" => &target.front,
                "back" => &target.back,
                _ => return Err(conflict()),
            };
            if !patch.is_null()
                || tail.is_empty()
                || !original.ends_with(tail)
                || target.revision != 1
            {
                return Err(conflict());
            }
            patch = json!({"field":name,"value":format!("{tail}{suffix}")});
        }
        Ok(patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_while_waiting_for_split_stays_on_last_card() {
        let mut c = Client::default();
        for id in ["first", "last"] {
            c.view.cards.insert(
                id.into(),
                Card {
                    id: id.into(),
                    revision: 1,
                    front: "字字".into(),
                    ..Default::default()
                },
            );
        }
        c.begin("first").unwrap();
        c.draft.as_mut().unwrap().lease = "t".into();
        c.edit("front", &"字".repeat(302));
        let sent = c.save("op").unwrap();
        c.edit("front", &format!("{}追写", "字".repeat(302)));
        assert_eq!(c.continuation(&sent, "last").unwrap()["value"], "字字追写");
        c.edit("front", "修改了开头");
        assert_eq!(c.continuation(&sent, "last"), Err(error("SPLIT_CHANGED")));
        assert_eq!(c.draft.unwrap().card.front, "修改了开头");
    }
}
