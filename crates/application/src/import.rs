use super::*;
pub(super) fn legacy(data: &V, assets: &mut Map<String, Vec<u8>>) -> Result<View> {
    use base64::Engine;
    let invalid = || error("INVALID_IMPORT");
    let mut v = View {
        epoch: id(),
        ..Default::default()
    };
    let mut ids = Set::new();
    for b in data["boxes"].as_array().ok_or_else(invalid)? {
        let x: BoxInfo = serde_json::from_value(b.clone()).map_err(|_| invalid())?;
        if x.id.is_empty() || !ids.insert(x.id.clone()) {
            return Err(invalid());
        }
        v.boxes.push(BoxInfo {
            id: x.id,
            name: x.name,
            sort: if x.sort == "manual" {
                "manual"
            } else {
                "number"
            }
            .into(),
            color: x.color,
            ..Default::default()
        });
    }
    let mut mapping = Map::new();
    let cards = data["cards"].as_array().ok_or_else(invalid)?;
    for c in cards {
        if mapping.insert(need(c, "id")?.to_string(), id()).is_some() {
            return Err(invalid());
        }
    }
    for x in cards {
        let b = strv(x, "box");
        if !b.is_empty() && !ids.contains(b) {
            return Err(invalid());
        }
        let mut c = Card {
            id: mapping[strv(x, "id")].clone(),
            num: strv(x, "num").into(),
            title: strv(x, "title").into(),
            box_id: b.into(),
            art: strv(x, "art").into(),
            ..Default::default()
        };
        for (k, t) in [("f", &mut c.front), ("r", &mut c.back)] {
            *t = document::rewrite(strv(x, k), &mapping);
            while let Some(i) = t.find("](data:image/") {
                let j = i + 2;
                let end = j + t[j..].find(')').ok_or_else(invalid)?;
                let (_, raw) = t[j..end].split_once(";base64,").ok_or_else(invalid)?;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(raw)
                    .map_err(|_| invalid())?;
                let key = hash(&bytes);
                assets.insert(key.clone(), bytes);
                t.replace_range(j..end, &format!("asset:{key}"));
            }
        }
        v.order.push(c.id.clone());
        v.cards.insert(c.id.clone(), c);
    }
    for x in cards {
        let k = &mapping[strv(x, "id")];
        if let Some(prev) = mapping.get(strv(x, "prev")) {
            v.cards.get_mut(prev).unwrap().next.push(k.clone());
        }
        if let Some(nexts) = x["nexts"].as_array() {
            for n in nexts {
                if let Some(target) = n.as_str().and_then(|s| mapping.get(s)) {
                    let next = &mut v.cards.get_mut(k).unwrap().next;
                    if !next.contains(target) {
                        next.push(target.clone())
                    }
                }
            }
        }
    }
    for k in &v.order {
        let mut c = v.cards[k].clone();
        refresh(&v, &mut c, true)?;
        v.cards.insert(k.clone(), c);
    }
    for d in data["desks"].as_array().ok_or_else(invalid)? {
        let mut desk = Desk {
            id: id(),
            name: need(d, "name")?.into(),
            ..Default::default()
        };
        for (k, p) in d["p"].as_object().ok_or_else(invalid)? {
            let point: Vec<f64> = serde_json::from_value(p.clone()).map_err(|_| invalid())?;
            if point.len() < 2 {
                return Err(invalid());
            }
            desk.p
                .insert(mapping.get(k).ok_or_else(invalid)?.clone(), point);
        }
        for edge in d["edges"].as_array().ok_or_else(invalid)? {
            let pair: [String; 2] = serde_json::from_value(edge.clone()).map_err(|_| invalid())?;
            let [a, b] = pair.map(|k| mapping.get(&k).cloned().unwrap_or_default());
            if !desk.p.contains_key(&a) || !desk.p.contains_key(&b) {
                return Err(invalid());
            }
            desk.edges.push([a, b]);
        }
        v.desks.push(desk)
    }
    if v.desks.is_empty() {
        return Err(invalid());
    }
    let limit = data["size"].as_u64().unwrap_or(300) as usize;
    let size = |s: &str| if s == "limit" { limit } else { 0 };
    v.settings = Settings {
        front: size(strv(data, "mode")),
        back: size(strv(data, "rear")),
        scroll_front: data["mode"] == "fixed",
        scroll_back: data["rear"] == "fixed",
    };
    Ok(v)
}
