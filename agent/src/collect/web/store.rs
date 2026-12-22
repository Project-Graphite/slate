use crate::config;
use crate::hub::Hub;
use crate::log;
use crate::registry::Registry;
use crate::server::now_ms;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const KEYS: usize = 200;
const MESSAGES: usize = 100;
const HISTORY: usize = 40;
const SPARK: usize = 200;
const ROWS: usize = 50;

pub struct Store {
    hub: Arc<Hub>,
    folder: PathBuf,
    state: Mutex<State>,
}

struct State {
    pushed: BTreeMap<String, Value>,
    inbox: Vec<Value>,
}

pub fn kept<T: DeserializeOwned + Default>(path: &Path) -> T {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            log::write(&format!("{} is unreadable: {error}", path.display()));
            T::default()
        }),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                log::write(&format!("{} could not be read: {error}", path.display()));
            }
            T::default()
        }
    }
}

fn words(value: &Value, limit: usize) -> Option<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => return None,
    };
    let text = text.trim().chars().take(limit).collect::<String>();
    (!text.is_empty()).then_some(text)
}

fn level(value: &Value) -> Option<&'static str> {
    Some(match value.as_str()?.to_ascii_lowercase().as_str() {
        "ok" | "green" | "good" | "passed" | "success" => "ok",
        "warn" | "warning" | "yellow" | "orange" => "warn",
        "error" | "red" | "bad" | "failed" | "critical" => "error",
        _ => return None,
    })
}

fn plain(value: &Value) -> Value {
    match value {
        Value::Number(_) | Value::Bool(_) => value.clone(),
        Value::String(_) => {
            let text = words(value, 500).unwrap_or_default();
            match (text.parse::<f64>(), text.as_str()) {
                (Ok(number), _) if number.is_finite() => json!(number),
                (_, "true") => true.into(),
                (_, "false") => false.into(),
                _ => text.into(),
            }
        }
        _ => Value::Null,
    }
}

fn entry(body: &Value, before: Option<&Value>, ttl: Option<u64>) -> Value {
    let empty = Map::new();
    let fields = body.as_object().unwrap_or(&empty);
    let value = plain(if body.is_object() {
        &body["value"]
    } else {
        body
    });
    let mut entry = json!({"value": value, "at": now_ms()});
    for (from, to, limit) in [
        ("title", "title", 80),
        ("label", "title", 80),
        ("unit", "unit", 16),
        ("sub", "sub", 200),
        ("icon", "icon", 24),
    ] {
        if let Some(text) = fields.get(from).and_then(|found| words(found, limit))
            && entry[to].is_null()
        {
            entry[to] = text.into();
        }
    }
    if let Some(state) = ["state", "level", "color"]
        .iter()
        .find_map(|key| fields.get(*key).and_then(level))
        .or_else(|| level(&entry["value"]))
    {
        entry["state"] = state.into();
    }
    for key in ["progress", "min", "max"] {
        if let Some(number) = fields.get(key).and_then(Value::as_f64) {
            entry[key] = json!(number);
        }
    }
    let given = ["spark", "sparkline"]
        .iter()
        .find_map(|key| fields.get(*key).and_then(Value::as_array));
    let spark = match given {
        Some(given) => given.iter().filter_map(Value::as_f64).collect::<Vec<_>>(),
        None => {
            let mut history = before
                .and_then(|before| before["spark"].as_array())
                .map(|spark| spark.iter().filter_map(Value::as_f64).collect::<Vec<_>>())
                .unwrap_or_default();
            history.extend(entry["value"].as_f64());
            history.split_off(history.len().saturating_sub(HISTORY))
        }
    };
    if !spark.is_empty() {
        entry["spark"] = json!(spark[spark.len().saturating_sub(SPARK)..]);
    }
    if let Some(items) = fields.get("items").and_then(Value::as_array) {
        entry["items"] = items
            .iter()
            .take(ROWS)
            .map(|item| {
                json!({
                    "label": words(&item["label"], 80),
                    "value": plain(&item["value"]),
                    "state": level(&item["state"]).or_else(|| level(&item["level"])),
                })
            })
            .collect();
    }
    if let Some(ttl) = ttl
        .or_else(|| fields.get("ttl").and_then(Value::as_u64))
        .filter(|ttl| *ttl > 0)
    {
        entry["until"] = (now_ms() + ttl.min(31_536_000) * 1_000).into();
    }
    entry
}

pub fn named(key: &str) -> bool {
    (1..=64).contains(&key.len())
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
}

impl Store {
    pub fn open(hub: Arc<Hub>, folder: &Path) -> Self {
        let store = Self {
            state: Mutex::new(State {
                pushed: kept(&folder.join("pushed.json")),
                inbox: kept(&folder.join("inbox.json")),
            }),
            hub,
            folder: folder.to_owned(),
        };
        let state = store.state.lock().unwrap();
        store.hub.publish("pushed", &json!(state.pushed));
        store
            .hub
            .publish("inbox", &json!({"messages": state.inbox}));
        drop(state);
        store
    }

    fn keep(&self, name: &str, value: &Value) -> Result<(), String> {
        config::write(&self.folder.join(name), value.to_string().as_bytes())
            .map_err(|error| format!("Slate could not save it: {error}"))
    }

    fn keep_pushed(&self, state: &State) -> Result<(), String> {
        let pushed = json!(state.pushed);
        self.hub.publish("pushed", &pushed);
        self.keep("pushed.json", &pushed)
    }

    fn keep_inbox(&self, state: &State) -> Result<(), String> {
        self.hub.publish("inbox", &json!({"messages": state.inbox}));
        self.keep("inbox.json", &json!(state.inbox))
    }

    fn reached(&self, said: &str) -> String {
        if self.hub.devices().is_empty() {
            "Slate keeps it. No tablet is connected".to_owned()
        } else {
            said.to_owned()
        }
    }

    pub fn pushed(&self) -> Value {
        json!(self.state.lock().unwrap().pushed)
    }

    pub fn push(&self, key: &str, body: &Value, ttl: Option<u64>) -> Result<String, String> {
        if !named(key) {
            return Err(
                "A key is up to 64 letters, digits, dots, dashes or underscores".to_owned(),
            );
        }
        let mut state = self.state.lock().unwrap();
        if !state.pushed.contains_key(key) && state.pushed.len() >= KEYS {
            return Err(format!("Slate keeps {KEYS} keys. Remove one first"));
        }
        let entry = entry(body, state.pushed.get(key), ttl);
        state.pushed.insert(key.to_owned(), entry);
        self.keep_pushed(&state)?;
        Ok(self.reached(&format!("{key} is on the device")))
    }

    pub fn remove(&self, key: &str) -> Result<String, String> {
        let mut state = self.state.lock().unwrap();
        state
            .pushed
            .remove(key)
            .ok_or_else(|| format!("There is no key {key}"))?;
        self.keep_pushed(&state)?;
        Ok(format!("{key} is removed"))
    }

    pub fn expire(&self, now: u64) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        let before = state.pushed.len();
        state
            .pushed
            .retain(|_, entry| entry["until"].as_u64().is_none_or(|until| until > now));
        if state.pushed.len() == before {
            return Ok(());
        }
        self.keep_pushed(&state)
    }

    pub fn notify(&self, message: &Value) -> Result<String, String> {
        let title = words(&message["title"], 200).unwrap_or_default();
        let text = words(&message["text"], 4_000).unwrap_or_default();
        if title.is_empty() && text.is_empty() {
            return Err("A message needs a title or a text".to_owned());
        }
        let level = level(&message["level"]).unwrap_or("info");
        let mut state = self.state.lock().unwrap();
        let at = now_ms();
        let newest = state
            .inbox
            .first()
            .and_then(|newest| newest["id"].as_u64())
            .unwrap_or_default();
        state.inbox.insert(
            0,
            json!({"id": at.max(newest + 1), "title": title, "text": text, "level": level, "at": at}),
        );
        state.inbox.truncate(MESSAGES);
        self.keep_inbox(&state)?;
        let sound = message["sound"] == true || message["sound"] == "true";
        self.hub.broadcast(
            format!(
                "{}\n",
                json!({"t": "banner", "title": title, "text": text, "level": level, "sound": sound})
            )
            .into(),
        );
        Ok(self.reached("The message is on the device"))
    }

    fn clear(&self, id: Option<u64>) -> Result<String, String> {
        let mut state = self.state.lock().unwrap();
        match id {
            Some(id) => state.inbox.retain(|message| message["id"] != id),
            None => state.inbox.clear(),
        }
        self.keep_inbox(&state)?;
        Ok(match id {
            Some(_) => "The message is removed".to_owned(),
            None => "The messages are cleared".to_owned(),
        })
    }
}

pub fn register(registry: &mut Registry, store: &Arc<Store>) {
    registry.hub.know("pushed");
    registry.hub.know("inbox");
    let acting = store.clone();
    registry.family("inbox", &[], move |message| {
        match message["act"].as_str().unwrap_or_default() {
            "inbox.clear" => acting.clear(None),
            "inbox.remove" => {
                acting.clear(Some(message["id"].as_u64().ok_or("a message is needed")?))
            }
            other => Err(format!("unknown action {other}")),
        }
        .map(Value::from)
    });
    let acting = store.clone();
    registry.family("pushed", &[], move |message| {
        match message["act"].as_str().unwrap_or_default() {
            "pushed.set" => acting.push(
                message["key"].as_str().ok_or("a key is needed")?,
                &message["value"],
                None,
            ),
            "pushed.remove" => acting.remove(message["key"].as_str().ok_or("a key is needed")?),
            other => Err(format!("unknown action {other}")),
        }
        .map(Value::from)
    });
    let expiring = store.clone();
    let config = registry.config.clone();
    registry.always("pushed", move |_| {
        loop {
            if let Err(why) = expiring.expire(now_ms()) {
                log::write(&why);
            }
            config.pause("webhooks", Duration::from_secs(5));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::web::scratch;

    #[test]
    fn a_value_is_shaped_kept_and_expires() {
        let folder = scratch("store");
        let hub = Arc::new(Hub::default());
        let store = Store::open(hub.clone(), &folder);
        store.push("cpu", &json!("21.5"), None).unwrap();
        store.push("cpu", &json!(30), None).unwrap();
        store
            .push(
                "build",
                &json!({"value": "failed", "label": "Build"}),
                Some(5),
            )
            .unwrap();
        let pushed = hub.last("pushed").unwrap();
        assert_eq!(pushed["cpu"]["spark"], json!([21.5, 30.0]));
        assert_eq!(pushed["build"]["state"], "error");
        assert_eq!(pushed["build"]["title"], "Build");
        for bad in ["", "a b", "../x", &"k".repeat(65)] {
            assert!(store.push(bad, &json!(1), None).is_err(), "{bad}");
        }
        store.expire(now_ms() + 6_000).unwrap();
        assert!(store.pushed()["build"].is_null());
        assert_eq!(Store::open(hub, &folder).pushed()["cpu"]["value"], 30);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn messages_are_newest_first_and_can_be_cleared() {
        let folder = scratch("inbox");
        let hub = Arc::new(Hub::default());
        let store = Store::open(hub.clone(), &folder);
        assert!(store.notify(&json!({"level": "error"})).is_err());
        store.notify(&json!({"title": "one"})).unwrap();
        store.notify(&json!({"text": "two"})).unwrap();
        let messages = hub.last("inbox").unwrap()["messages"].clone();
        assert_eq!(messages[0]["text"], "two");
        assert!(messages[0]["id"].as_u64() > messages[1]["id"].as_u64());
        store.clear(messages[0]["id"].as_u64()).unwrap();
        store.clear(None).unwrap();
        assert_eq!(hub.last("inbox").unwrap()["messages"], json!([]));
        fs::remove_dir_all(folder).unwrap();
    }
}
