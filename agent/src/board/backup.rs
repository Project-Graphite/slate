use super::catalog::Catalog;
use super::edit::imported;
use super::model::Board;
use crate::apps::base64;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut held, mut bits) = (0u32, 0);
    for letter in text.bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    Some(bytes)
}

pub fn text(board: &Board, read: impl Fn(&str) -> Option<Vec<u8>>) -> String {
    let files: Map<String, Value> = board
        .files()
        .into_iter()
        .filter_map(|id| read(&id).map(|bytes| (id, base64(&bytes).into())))
        .collect();
    json!({"slate": 1, "board": board, "files": files}).to_string()
}

pub struct Restored {
    pub board: Board,
    pub files: BTreeMap<String, Vec<u8>>,
}

pub fn restored(text: &str, current: &Board, catalog: &Catalog) -> Result<Restored, String> {
    let not_layout = |_| "That file is not a Slate layout".to_owned();
    let mut whole: Value =
        serde_json::from_str(text).map_err(|_| "That file is not a Slate layout".to_owned())?;
    if whole.get("slate").is_none() {
        let layout: Board = serde_json::from_value(whole).map_err(not_layout)?;
        let mut board = current.clone();
        board.pages = imported(layout, catalog)?.pages;
        return Ok(Restored {
            board,
            files: BTreeMap::new(),
        });
    }
    let layout: Board = serde_json::from_value(whole["board"].take()).map_err(not_layout)?;
    let mut board = imported(layout.kept(), catalog)?;
    let files = whole["files"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(id, data)| {
            data.as_str()
                .and_then(unbase64)
                .map(|bytes| (id.clone(), bytes))
                .ok_or_else(|| "That file is damaged".to_owned())
        })
        .collect::<Result<_, _>>()?;
    match current.preferences.get("kiosk") {
        Some(kiosk) => board.preferences.insert("kiosk".to_owned(), kiosk.clone()),
        None => board.preferences.remove("kiosk"),
    };
    Ok(Restored { board, files })
}
