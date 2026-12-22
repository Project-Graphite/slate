use crate::apps::base64;
use crate::config::Config;
use crate::registry::Registry;
use crate::services::{Ask, Field, Service};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const FILE: u64 = 4 * 1024 * 1024;

const MANIFEST: &str = r#"{
  "name": "Example",
  "options": [{ "key": "greeting", "title": "Greeting", "default": "Hello" }],
  "topics": ["stats", "pushed"],
  "actions": ["media.toggle"]
}
"#;

const PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
  body { margin: 0; height: 100vh; display: grid; place-content: center; gap: 12px; text-align: center; background: transparent; color: #e8e8ea; font: 16px sans-serif }
  strong { font-size: 40px; font-weight: 300 }
  button { min-height: 48px; padding: 0 20px; border: 1px solid #3a3a40; border-radius: 12px; background: #1c1c1f; color: inherit }
</style>
<p id="greeting"></p>
<strong id="cpu">-</strong>
<button id="play">Play or pause</button>
<script>
  greeting.textContent = slate.options.greeting || "Hello"
  slate.on("stats", (stats) => (cpu.textContent = "CPU " + Math.round(stats.cpu) + "%"))
  play.onclick = () => slate.act("media.toggle")
</script>
"#;

static SERVICE: Service = Service {
    id: "widgets",
    name: "Your own widgets",
    about: "Pages of your own from the widgets folder on this PC",
    group: "Web",
    help: "A widget may only run the actions listed here, and only right after you touch it. Make the folder with the button above",
    page: "",
    many: false,
    fields: &[Field {
        key: "actions",
        title: "Actions your own widgets may run, one per line",
        ask: Ask::Lines("media.toggle\nsonar.*"),
        needed: false,
    }],
    topics: &[],
    check: |account| {
        Ok(format!(
            "Widgets may run {} listed actions",
            account.lines("actions").len()
        ))
    },
};

pub fn example(widgets: &Path) -> Result<(), String> {
    let folder = widgets.join("example");
    if folder.exists() {
        return Ok(());
    }
    fs::create_dir_all(&folder)
        .and_then(|()| fs::write(folder.join("slate.json"), MANIFEST))
        .and_then(|()| fs::write(folder.join("index.html"), PAGE))
        .map_err(|error| format!("The example was not written: {error}"))
}

fn plain(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

fn inside(widgets: &Path, folder: &str, path: &str) -> Result<PathBuf, String> {
    let outside = || "That file is not part of the widget".to_owned();
    if !plain(folder) || !path.split('/').all(plain) {
        return Err(outside());
    }
    let root = widgets.join(folder).canonicalize().map_err(|_| outside())?;
    let file = root
        .join(path)
        .canonicalize()
        .map_err(|_| format!("There is no {path} in the widget"))?;
    file.starts_with(&root).then_some(file).ok_or_else(outside)
}

fn kind(path: &str) -> &'static str {
    let ending = path.rsplit('.').next().unwrap_or_default();
    match ending.to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        _ => "text/plain",
    }
}

fn read(widgets: &Path, folder: &str, path: &str) -> Result<Vec<u8>, String> {
    let file = inside(widgets, folder, path)?;
    if fs::metadata(&file)
        .map_err(|error| error.to_string())?
        .len()
        > FILE
    {
        return Err(format!("{path} is larger than 4 MB"));
    }
    fs::read(file).map_err(|error| format!("{path} could not be read: {error}"))
}

fn manifest(widgets: &Path, folder: &str) -> Result<Value, String> {
    let written = if widgets.join(folder).join("slate.json").exists() {
        serde_json::from_slice::<Value>(&read(widgets, folder, "slate.json")?)
            .map_err(|error| format!("slate.json of {folder} is not valid: {error}"))?
    } else {
        json!({})
    };
    let texts = |value: &Value| {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let options = written["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|option| {
            let key = option["key"].as_str()?;
            Some(json!({
                "key": key,
                "title": option["title"].as_str().unwrap_or(key),
                "default": option["default"].as_str().unwrap_or_default(),
                "choices": texts(&option["choices"]),
            }))
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "folder": folder,
        "name": written["name"].as_str().unwrap_or(folder),
        "options": options,
        "topics": texts(&written["topics"]),
        "actions": texts(&written["actions"]),
    }))
}

fn listed(widgets: &Path) -> Vec<Value> {
    let mut folders = fs::read_dir(widgets)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().join("index.html").is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect::<Vec<_>>();
    folders.sort();
    folders
        .iter()
        .map(|folder| {
            manifest(widgets, folder)
                .unwrap_or_else(|why| json!({"folder": folder, "name": folder, "why": why}))
        })
        .collect()
}

fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let widgets = config.folder().join("widgets");
    let folder = message["folder"].as_str().unwrap_or_default();
    match message["act"].as_str().unwrap_or_default() {
        "webpage.widgets" => Ok(listed(&widgets).into()),
        "webpage.load" => {
            inside(&widgets, folder, "index.html")?;
            let mut loaded = manifest(&widgets, folder)?;
            let account = config.account(SERVICE.id);
            loaded["allowed"] = json!(
                account
                    .as_ref()
                    .map(|account| account.lines("actions"))
                    .unwrap_or_default()
            );
            Ok(loaded)
        }
        "webpage.file" => {
            let path = message["path"].as_str().unwrap_or_default();
            let bytes = read(&widgets, folder, path)?;
            Ok(json!({"kind": kind(path), "data": base64(&bytes)}))
        }
        other => Err(format!("unknown action {other}")),
    }
}

pub fn register(registry: &mut Registry) {
    registry.service(&SERVICE);
    let config = registry.config.clone();
    registry.family("webpage", &[], move |message| act(&config, message));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::web::scratch;

    #[test]
    fn a_widget_gives_its_own_files_and_nothing_beside_them() {
        let folder = scratch("pages");
        let widgets = folder.join("widgets");
        example(&widgets).unwrap();
        fs::write(folder.join("secret.txt"), "no").unwrap();
        fs::write(widgets.join("beside.txt"), "no").unwrap();
        let found = listed(&widgets);
        assert_eq!(
            (found[0]["name"].as_str(), found[0]["folder"].as_str()),
            (Some("Example"), Some("example"))
        );
        assert_eq!(found[0]["actions"], json!(["media.toggle"]));
        assert!(
            read(&widgets, "example", "index.html")
                .unwrap()
                .starts_with(b"<!doctype")
        );
        for (name, path) in [
            ("example", "../beside.txt"),
            ("example", "..\\beside.txt"),
            ("..", "secret.txt"),
            ("example", "C:/Windows/win.ini"),
            ("example", "/index.html"),
            ("", "beside.txt"),
        ] {
            assert!(read(&widgets, name, path).is_err(), "{name} {path}");
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
