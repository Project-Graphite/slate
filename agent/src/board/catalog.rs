use super::model::{Page, Tile};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Kind {
    pub kind: String,
    pub title: String,
    pub about: String,
    pub group: String,
    pub icon: String,
    pub width: i64,
    pub height: i64,
    pub min_width: i64,
    pub min_height: i64,
    pub keys: bool,
    pub sets: bool,
    pub topic: Option<String>,
    pub action: Option<String>,
    pub wants: Vec<String>,
    pub uses: Vec<String>,
    pub options: Vec<Value>,
}

impl Kind {
    pub fn offers(&self, key: &str, chosen: &str) -> bool {
        self.options.iter().any(|option| {
            option["key"] == key
                && (option["typed"].is_string()
                    || option["choices"]
                        .as_array()
                        .is_some_and(|choices| choices.iter().any(|choice| choice[0] == chosen)))
        })
    }

    pub fn label(&self, key: &str, value: &str) -> Option<&str> {
        self.options.iter().find(|option| option["key"] == key)?["choices"]
            .as_array()?
            .iter()
            .find(|choice| choice[0] == value)?[1]
            .as_str()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Setting {
    pub group: String,
    pub part: String,
    pub key: String,
    pub title: String,
    pub choices: Vec<(String, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typed: Option<String>,
    pub way: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sets: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub colours: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Template {
    pub id: String,
    pub title: String,
    pub about: String,
    pub icon: String,
    pub needs: Vec<String>,
    pub tiles: Vec<Tile>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Defaults {
    pub wide: Vec<Page>,
    pub phone: Vec<Page>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct KeySet {
    pub id: String,
    pub name: String,
    pub keys: Vec<Value>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Size {
    pub name: String,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Catalog {
    pub kinds: Vec<Kind>,
    pub settings: Vec<Setting>,
    pub preferences: Map<String, Value>,
    pub looks: Vec<String>,
    pub templates: Vec<Template>,
    pub defaults: Defaults,
    pub sets: Vec<KeySet>,
    pub sizes: Vec<Size>,
    pub icons: Map<String, Value>,
    pub ready: Vec<Value>,
}

impl Catalog {
    pub fn kind(&self, name: &str) -> Option<&Kind> {
        self.kinds.iter().find(|kind| kind.kind == name)
    }

    pub fn setting(&self, key: &str) -> Option<&Setting> {
        self.settings.iter().find(|setting| setting.key == key)
    }

    pub fn styles(&self) -> Vec<Value> {
        self.settings
            .iter()
            .filter(|setting| setting.way == "style")
            .flat_map(|setting| {
                setting
                    .choices
                    .iter()
                    .map(move |(id, title)| json!({"title": title, "set": setting.sets.get(id)}))
            })
            .collect()
    }

    pub fn least(&self, kind: &str) -> (i64, i64) {
        self.kind(kind)
            .map_or((1, 1), |kind| (kind.min_width, kind.min_height))
    }

    pub fn tile(&self, kind: &str, x: i64, y: i64) -> Tile {
        let (w, h) = self
            .kind(kind)
            .map_or((1, 1), |kind| (kind.width, kind.height));
        Tile {
            id: super::model::new_id(),
            kind: kind.to_owned(),
            x,
            y,
            w,
            h,
            ..Tile::default()
        }
    }

    pub fn size(&self, page: &mut Page) {
        for tile in &mut page.tiles {
            self.size_tile(tile);
        }
    }

    fn size_tile(&self, tile: &mut Tile) {
        if let Some(kind) = self.kind(&tile.kind) {
            if tile.w == 0 {
                tile.w = kind.width;
            }
            if tile.h == 0 {
                tile.h = kind.height;
            }
        }
        for child in &mut tile.stack {
            self.size_tile(child);
        }
    }
}
