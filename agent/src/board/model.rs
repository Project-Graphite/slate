use crate::server::{hex, random};
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const COLUMNS: i64 = 12;
pub const ROWS: i64 = 8;

pub fn new_id() -> String {
    hex(&random::<4>().expect("Windows gives random bytes"))
}

fn columns() -> i64 {
    COLUMNS
}

fn rows() -> i64 {
    ROWS
}

fn is_zero(size: &i64) -> bool {
    *size == 0
}

fn is_columns(columns: &i64) -> bool {
    *columns == COLUMNS
}

fn is_rows(rows: &i64) -> bool {
    *rows == ROWS
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    #[serde(default = "new_id")]
    pub id: String,
    pub kind: String,
    pub x: i64,
    pub y: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub w: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub h: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Value>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stack: Vec<Tile>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Tile {
    pub fn overlaps(&self, other: &Tile) -> bool {
        self.id != other.id
            && self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    pub fn with_stacked(&self) -> impl Iterator<Item = &Tile> {
        std::iter::once(self).chain(&self.stack)
    }

    pub fn renewed(&self) -> Tile {
        let mut tile = self.clone();
        tile.id = new_id();
        for child in &mut tile.stack {
            child.id = new_id();
        }
        tile
    }

    pub fn renew_keys(&mut self) {
        for key in &mut self.keys {
            key["id"] = new_id().into();
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub id: String,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Page {
    #[serde(default = "new_id")]
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<Tile>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default = "columns", skip_serializing_if = "is_columns")]
    pub columns: i64,
    #[serde(default = "rows", skip_serializing_if = "is_rows")]
    pub rows: i64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub look: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fitted: BTreeMap<String, Vec<Spot>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

fn stays(value: &mut Value) -> bool {
    if value["kind"] == "TABLET_APPS" || *value == json!({"type": "tool", "what": "apps"}) {
        return false;
    }
    let mut whole = true;
    match value {
        Value::Array(list) => list.retain_mut(stays),
        Value::Object(map) => map.retain(|name, inside| {
            let kept = stays(inside);
            whole &= kept || name == "held";
            kept
        }),
        _ => {}
    }
    whole
}

fn remaining<'de, D: Deserializer<'de>>(source: D) -> Result<Vec<Page>, D::Error> {
    let mut pages = Value::deserialize(source)?;
    stays(&mut pages);
    Vec::deserialize(pages).map_err(D::Error::custom)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub name: String,
    #[serde(deserialize_with = "remaining")]
    pub pages: Vec<Page>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    #[serde(deserialize_with = "remaining")]
    pub pages: Vec<Page>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub preferences: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved: Vec<Layout>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

const PICTURE: &str = "pic:";
pub const FONT: &str = "font";
pub const DROP_PAGE: &str = "dropPage";

fn marks(value: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(id) = map
                .get("icon")
                .and_then(Value::as_str)
                .and_then(|icon| icon.strip_prefix(PICTURE))
            {
                found.insert(id.to_owned());
            }
            map.values().for_each(|value| marks(value, found));
        }
        Value::Array(list) => list.iter().for_each(|value| marks(value, found)),
        _ => {}
    }
}

impl Board {
    pub fn kept(mut self) -> Board {
        self.rest.remove("tools");
        self.rest.remove("fresh");
        self
    }

    pub fn tiles(&self) -> impl Iterator<Item = &Tile> {
        self.pages
            .iter()
            .flat_map(|page| &page.tiles)
            .flat_map(Tile::with_stacked)
    }

    pub fn preference(&self, key: &str) -> &str {
        self.preferences
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    pub fn home(&self) -> usize {
        let home = self.preference("homePage");
        self.pages
            .iter()
            .position(|page| page.id == home)
            .or_else(|| {
                let dropped = self.preference(DROP_PAGE);
                self.pages.iter().position(|page| page.id != dropped)
            })
            .unwrap_or(0)
    }

    pub fn files(&self) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let pages = self
            .pages
            .iter()
            .chain(self.saved.iter().flat_map(|layout| &layout.pages));
        for page in pages {
            if let Some(id) = page.icon.strip_prefix(PICTURE) {
                found.insert(id.to_owned());
            }
            found.extend(page.look.get("wallpaper").cloned());
            for tile in page.tiles.iter().flat_map(Tile::with_stacked) {
                tile.keys.iter().for_each(|key| marks(key, &mut found));
            }
        }
        found.insert(self.preference("wallpaper").to_owned());
        found.remove("");
        if self.preference(FONT) == "OWN"
            || self
                .pages
                .iter()
                .any(|page| page.look.get(FONT).is_some_and(|font| font == "OWN"))
        {
            found.insert(FONT.to_owned());
        }
        found
    }
}
