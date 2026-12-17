//! Version 1 wire types. Identifiers have meaning only in the selected workspace.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap as Map;
pub type Result<T> = std::result::Result<T, Value>;
pub fn error(code: &str) -> Value {
    json!({"error":code})
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub num: String,
    pub front: String,
    pub back: String,
    pub box_id: String,
    pub revision: u64,
    pub fields: Map<String, u64>,
    pub labels: Map<String, String>,
    pub links: Vec<String>,
    pub next: Vec<String>,
    pub deleted: String,
    pub over: bool,
    pub art: String,
}
impl Card {
    pub fn label(&self) -> String {
        if !self.title.is_empty() {
            self.title.clone()
        } else if !self.num.is_empty() {
            self.num.clone()
        } else {
            let s: String = self.front.chars().take(18).collect();
            if s.is_empty() { "无题".into() } else { s }
        }
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BoxInfo {
    pub id: String,
    pub name: String,
    pub sort: String,
    pub color: String,
    pub deleted: bool,
    pub revision: u64,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Desk {
    pub id: String,
    pub name: String,
    pub p: Map<String, Vec<f64>>,
    pub edges: Vec<[String; 2]>,
    pub revision: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub front: usize,
    pub back: usize,
    pub scroll_front: bool,
    pub scroll_back: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            front: 300,
            back: 0,
            scroll_front: false,
            scroll_back: false,
        }
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
pub struct View {
    pub seq: u64,
    pub epoch: String,
    pub cards: Map<String, Card>,
    pub boxes: Vec<BoxInfo>,
    pub order: Vec<String>,
    pub desks: Vec<Desk>,
    pub settings: Settings,
}
impl View {
    pub fn live(&self, id: &str) -> Result<&Card> {
        self.cards
            .get(id)
            .filter(|c| c.deleted.is_empty())
            .ok_or_else(|| error("NOT_FOUND"))
    }
    pub fn related(&self, id: &str) -> Vec<String> {
        self.cards
            .values()
            .filter(|c| {
                c.deleted.is_empty()
                    && (c.links.iter().chain(&c.next).any(|s| s == id)
                        || self.cards.get(id).is_some_and(|x| x.next.contains(&c.id)))
            })
            .map(|c| c.id.clone())
            .collect()
    }
    pub fn changes(&self, old: &Self) -> Value {
        let mut v = json!({"seq":self.seq,"epoch":self.epoch});
        let mut cards = Map::new();
        for (id, c) in &self.cards {
            if old.cards.get(id) != Some(c) {
                cards.insert(id, Some(c));
            }
        }
        for id in old.cards.keys() {
            if !self.cards.contains_key(id) {
                cards.insert(id, None);
            }
        }
        v["cards"] = json!(cards);
        if old.order != self.order {
            v["order"] = json!(self.order)
        }
        if old.boxes != self.boxes {
            v["boxes"] = json!(self.boxes)
        }
        if old.desks != self.desks {
            v["desks"] = json!(self.desks)
        }
        if old.settings != self.settings {
            v["settings"] = json!(self.settings)
        }
        v
    }
}
