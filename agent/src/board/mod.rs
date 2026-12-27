mod backup;
mod catalog;
mod document;
mod edit;
mod files;
mod fit;
mod model;
#[cfg(test)]
mod tests;

use crate::collect::looks;
use crate::collect::sensors::abilities;
use crate::config::{self, Device};
use crate::server::Server;
use crate::{apps, log};
pub use backup::unbase64;
use catalog::{Catalog, Setting};
use document::{Screen, Shown, document};
use edit::{App, Context};
use files::Files;
use model::{Board, FONT, Tile};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

const UNDOS: usize = 30;
const NEW_PAGES: [&str; 5] = [
    "add",
    "page.add",
    "page.duplicate",
    "page.template",
    "tile.copy",
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    name: String,
    revision: u64,
    phone: bool,
    screen: Screen,
    ready: Option<Value>,
    lacks: Vec<String>,
    board: Board,
}

#[derive(Default)]
struct State {
    catalog: Option<Arc<Catalog>>,
    print: Option<(String, u64)>,
    devices: BTreeMap<String, Stored>,
    outside: HashMap<String, u64>,
    undo: HashMap<String, Vec<(Board, Board)>>,
    redo: HashMap<String, Vec<(Board, Board)>>,
    shown: HashMap<String, String>,
}

pub struct Boards {
    folder: PathBuf,
    files: Files,
    state: Mutex<State>,
}

fn parsed<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes)
        .inspect_err(|error| log::write(&format!("{} is unreadable: {error}", path.display())))
        .ok()
}

fn load(folder: &Path) -> BTreeMap<String, Stored> {
    let mut devices = BTreeMap::new();
    let Ok(entries) = fs::read_dir(folder) else {
        return devices;
    };
    let ids: HashSet<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let name = name.strip_suffix(".json")?;
            Some(name.strip_suffix(".previous").unwrap_or(name).to_owned())
        })
        .collect();
    for id in ids {
        let current = folder.join(format!("{id}.json"));
        let stored = parsed(&current).or_else(|| {
            if current.exists()
                && let Err(error) = fs::rename(&current, current.with_extension("unreadable"))
            {
                log::write(&format!("the unreadable board was not set aside: {error}"));
            }
            parsed(&folder.join(format!("{id}.previous.json")))
        });
        if let Some(stored) = stored {
            devices.insert(id, stored);
        }
    }
    devices
}

fn catalogue(message: &Value) -> Option<(Arc<Catalog>, (String, u64))> {
    let catalog = Catalog::deserialize(&message["catalogue"])
        .inspect_err(|error| log::write(&format!("the widget list was not understood: {error}")))
        .ok()?;
    let print = message["hash"].as_str()?.to_owned();
    Some((Arc::new(catalog), (print, message["version"].as_u64()?)))
}

fn has(server: &Server) -> HashSet<String> {
    server
        .hub
        .last("pc")
        .and_then(|pc| {
            pc["abilities"].as_array().map(|list| {
                list.iter()
                    .filter_map(|one| one.as_str().map(str::to_owned))
                    .collect()
            })
        })
        .unwrap_or_else(|| abilities::list().into_iter().map(str::to_owned).collect())
}

fn installed() -> Option<Vec<App>> {
    let found = apps::list()
        .inspect_err(|error| log::write(&format!("the apps were not listed: {}", error.message())))
        .ok()?;
    Some(
        found
            .as_array()?
            .iter()
            .filter_map(|app| {
                Some(App {
                    id: app["id"].as_str()?.to_owned(),
                    name: app["name"].as_str()?.to_owned(),
                })
            })
            .collect(),
    )
}

fn line(message: Value) -> Arc<str> {
    format!("{message}\n").into()
}

impl State {
    fn remember(&mut self, device: &str, step: (Board, Board)) {
        self.redo.remove(device);
        let steps = self.undo.entry(device.to_owned()).or_default();
        steps.push(step);
        if steps.len() > UNDOS {
            steps.remove(0);
        }
    }
}

impl Boards {
    pub fn new(folder: &Path) -> Self {
        let (catalog, print) = parsed::<Value>(&folder.join("catalogue.json"))
            .as_ref()
            .and_then(catalogue)
            .unzip();
        let mut devices = load(&folder.join("boards"));
        if let Some(catalog) = &catalog {
            for stored in devices.values_mut() {
                stored
                    .board
                    .pages
                    .iter_mut()
                    .for_each(|page| catalog.size(page));
            }
        }
        Self {
            folder: folder.to_owned(),
            files: Files::new(folder.to_owned()),
            state: Mutex::new(State {
                catalog,
                print,
                devices,
                ..State::default()
            }),
        }
    }

    fn keep(&self, device: &str, stored: &Stored) -> Result<(), String> {
        let folder = self.folder.join("boards");
        let current = folder.join(format!("{device}.json"));
        fs::create_dir_all(&folder)
            .and_then(|()| {
                if current.exists() {
                    fs::rename(&current, folder.join(format!("{device}.previous.json")))?;
                }
                config::write(&current, &serde_json::to_vec(stored)?)
            })
            .map_err(|error| {
                let why = format!("The layout was not saved: {error}");
                log::write(&why);
                why
            })
    }

    fn files_of(&self, device: &str, board: &Board) -> BTreeMap<String, String> {
        board
            .files()
            .into_iter()
            .filter_map(|id| {
                let print = if id.len() == 20 && id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    self.files.has(device, &id).then(|| id.clone())?
                } else {
                    files::print(&self.files.read(device, &id)?)
                };
                Some((id, print))
            })
            .collect()
    }

    fn board_line(&self, device: &str, stored: &Stored) -> Arc<str> {
        line(json!({
            "t": "board",
            "revision": stored.revision,
            "board": stored.board,
            "files": self.files_of(device, &stored.board),
        }))
    }

    fn need(&self, device: &str, board: &Board, out: &Sender<Arc<str>>) {
        for id in board.files() {
            if !self.files.has(device, &id) {
                let _ = out.send(line(json!({"t": "file.need", "id": id})));
            }
        }
    }

    pub fn hello(&self) -> Arc<str> {
        let print = self.state.lock().unwrap().print.clone();
        line(json!({"t": "board.hello", "catalogue": print.map(|print| print.0)}))
    }

    pub fn received(
        &self,
        server: &Server,
        device: &Device,
        mut message: Value,
        out: &Sender<Arc<str>>,
    ) {
        let kind = message["t"].as_str().unwrap_or_default().to_owned();
        match kind.as_str() {
            "catalogue" => self.learn(&message),
            "board.join" => self.join(server, device, &mut message, out),
            "board.put" => self.put(device, &mut message, out),
            "file.want" => {
                let id = message["id"].as_str().unwrap_or_default();
                if let Some(bytes) = self.files.read(&device.id, id) {
                    let _ = out.send(line(
                        json!({"t": "file", "id": id, "data": apps::base64(&bytes)}),
                    ));
                }
                return;
            }
            "file.put" => {
                let id = message["id"].as_str().unwrap_or_default();
                let Some(bytes) = message["data"].as_str().and_then(unbase64) else {
                    return;
                };
                if let Err(error) = self.files.put(&device.id, id, &bytes) {
                    log::write(&format!("a picture from the device was not saved: {error}"));
                }
            }
            "desk" => {
                self.seen(server, device, &mut message);
                return;
            }
            _ => return,
        }
        server.window.boards_changed();
    }

    fn learn(&self, message: &Value) {
        let Some((catalog, print)) = catalogue(message) else {
            return;
        };
        let mut state = self.state.lock().unwrap();
        if state.print.as_ref().is_some_and(|known| known.1 > print.1) {
            return;
        }
        for stored in state.devices.values_mut() {
            stored
                .board
                .pages
                .iter_mut()
                .for_each(|page| catalog.size(page));
        }
        let kept = json!({"hash": print.0, "version": print.1, "catalogue": message["catalogue"]});
        if let Err(error) = config::write(
            &self.folder.join("catalogue.json"),
            kept.to_string().as_bytes(),
        ) {
            log::write(&format!("the widget list was not kept: {error}"));
        }
        state.catalog = Some(catalog);
        state.print = Some(print);
    }

    fn sent_board(catalog: &Catalog, message: &mut Value) -> Option<Board> {
        let mut board = serde_json::from_value::<Board>(message["board"].take())
            .inspect_err(|error| {
                log::write(&format!("the device's layout was not understood: {error}"))
            })
            .ok()?
            .kept();
        board
            .pages
            .iter_mut()
            .chain(board.saved.iter_mut().flat_map(|layout| &mut layout.pages))
            .for_each(|page| catalog.size(page));
        (!board.pages.is_empty()).then_some(board)
    }

    fn join(&self, server: &Server, device: &Device, message: &mut Value, out: &Sender<Arc<str>>) {
        let phone = message["phone"] == true;
        let screen = Screen::of(
            message["screen"]["width"].as_f64().unwrap_or(1333.0),
            message["screen"]["height"].as_f64().unwrap_or(800.0),
        );
        let lacks = Vec::<String>::deserialize(&message["lacks"]).unwrap_or_default();
        let fresh = message["fresh"] == true;
        let apps = (fresh && !self.state.lock().unwrap().devices.contains_key(&device.id))
            .then(installed)
            .flatten();
        let mut state = self.state.lock().unwrap();
        let Some(catalog) = state.catalog.clone() else {
            return;
        };
        let known = state.devices.get(&device.id);
        let new = known.is_none();
        let mut stored = match known {
            Some(stored) => stored.clone(),
            None => {
                let Some(mut board) = Self::sent_board(&catalog, message) else {
                    return;
                };
                if fresh {
                    let has = has(server);
                    let context = Context {
                        catalog: &catalog,
                        has: &has,
                        phone,
                    };
                    board.pages = edit::default_pages(&context, apps.as_deref());
                }
                Stored {
                    revision: 1,
                    board,
                    ..Stored::default()
                }
            }
        };
        if new
            || stored.name != device.name
            || stored.phone != phone
            || stored.lacks != lacks
            || stored.screen.width == 0.0
        {
            stored.name.clone_from(&device.name);
            stored.phone = phone;
            stored.lacks = lacks;
            if stored.screen.width == 0.0 {
                stored.screen = screen;
            }
            if self.keep(&device.id, &stored).is_err() {
                return;
            }
        }
        let _ = out.send(self.board_line(&device.id, &stored));
        self.need(&device.id, &stored.board, out);
        state.devices.insert(device.id.clone(), stored);
    }

    fn put(&self, device: &Device, message: &mut Value, out: &Sender<Arc<str>>) {
        let base = message["base"].as_u64().unwrap_or_default();
        let mut state = self.state.lock().unwrap();
        let Some(catalog) = state.catalog.clone() else {
            return;
        };
        let outside = state.outside.get(&device.id).copied().unwrap_or_default();
        let Some(mut stored) = state.devices.get(&device.id).cloned() else {
            return;
        };
        let Some(board) = Self::sent_board(&catalog, message) else {
            return;
        };
        if base < outside {
            let _ = out.send(self.board_line(&device.id, &stored));
            return;
        }
        if board != stored.board {
            let before = std::mem::replace(&mut stored.board, board);
            stored.revision += 1;
            if self.keep(&device.id, &stored).is_err() {
                let _ = out.send(self.board_line(&device.id, &state.devices[&device.id]));
                return;
            }
            state.remember(&device.id, (before, stored.board.clone()));
        }
        let _ = out.send(line(
            json!({"t": "board.kept", "revision": stored.revision}),
        ));
        self.need(&device.id, &stored.board, out);
        state.devices.insert(device.id.clone(), stored);
    }

    fn seen(&self, server: &Server, device: &Device, message: &mut Value) {
        let mut state = self.state.lock().unwrap();
        let turned = message["shown"].as_str().is_some_and(|shown| {
            state
                .shown
                .insert(device.id.clone(), shown.to_owned())
                .as_deref()
                != Some(shown)
        });
        if turned {
            server.window.turned();
        }
        let Some(stored) = state.devices.get_mut(&device.id) else {
            return;
        };
        let screen = Screen::deserialize(&message["screen"]).ok();
        let ready = message["ready"].take();
        let mut changed = false;
        if let Some(screen) = screen.filter(|screen| screen.width > 0.0 && *screen != stored.screen)
        {
            stored.screen = screen;
            changed = true;
        }
        if ready.is_array() && stored.ready.as_ref() != Some(&ready) {
            stored.ready = Some(ready);
            changed = true;
        }
        if changed {
            let stored = stored.clone();
            let _ = self.keep(&device.id, &stored);
            server.window.boards_changed();
        }
    }

    pub fn shown(&self) -> Value {
        json!(self.state.lock().unwrap().shown)
    }

    pub fn common(&self, server: &Server) -> Value {
        let last = |topic| server.hub.last(topic).unwrap_or_default();
        let (off, mods) = (last("off"), last("mods"));
        let state = self.state.lock().unwrap();
        state.catalog.as_ref().map_or(Value::Null, |catalog| {
            document::common(catalog, &off, &mods)
        })
    }

    pub fn document(&self, server: &Server, device: &str) -> Value {
        let has = has(server);
        let state = self.state.lock().unwrap();
        let (Some(catalog), Some(stored)) = (&state.catalog, state.devices.get(device)) else {
            return Value::Null;
        };
        let context = Context {
            catalog,
            has: &has,
            phone: stored.phone,
        };
        let shown = Shown {
            board: &stored.board,
            screen: &stored.screen,
            shown: state.shown.get(device).map_or("", String::as_str),
            undo: state
                .undo
                .get(device)
                .and_then(|steps| steps.last())
                .is_some_and(|step| step.1 == stored.board),
            redo: state
                .redo
                .get(device)
                .and_then(|steps| steps.last())
                .is_some_and(|step| step.0 == stored.board),
            ready: stored.ready.as_ref(),
            lacks: &stored.lacks,
        };
        document(&shown, &context)
    }

    pub fn told(&self, device: &str) -> Value {
        let state = self.state.lock().unwrap();
        let (Some(catalog), Some(stored)) = (&state.catalog, state.devices.get(device)) else {
            return Value::Null;
        };
        let board = &stored.board;
        let title = |tile: &Tile| {
            let kind = catalog.kind(&tile.kind).map(|kind| kind.title.as_str());
            Some(tile.name.as_str())
                .filter(|name| !name.is_empty())
                .or(kind)
                .unwrap_or_default()
                .to_owned()
        };
        let shown = state.shown.get(device).map_or("", String::as_str);
        let page = board
            .pages
            .iter()
            .find(|page| page.id == shown)
            .or_else(|| board.pages.get(board.home()));
        let widgets = page
            .into_iter()
            .flat_map(|page| &page.tiles)
            .flat_map(Tile::with_stacked)
            .map(|tile| {
                let topic = catalog
                    .kind(&tile.kind)
                    .and_then(|kind| kind.topic.as_deref());
                json!({"id": tile.id, "title": title(tile), "kind": tile.kind, "topic": topic})
            })
            .collect::<Vec<_>>();
        let settings = catalog
            .settings
            .iter()
            .map(|setting| {
                let value = edit::read_setting(catalog, &board.preferences, &setting.key);
                (setting, value)
            })
            .collect::<Vec<_>>();
        let label = |setting: &Setting, value: &str| {
            setting
                .choices
                .iter()
                .find(|(key, _)| key == value)
                .map_or(
                    if setting.sets.is_empty() {
                        value
                    } else {
                        "Your own mix"
                    },
                    |(_, label)| label,
                )
                .to_owned()
        };
        json!({
            "pages": board.pages.iter().map(|page| json!({"id": page.id, "name": page.name})).collect::<Vec<_>>(),
            "page": page.map(|page| json!({"id": page.id, "name": page.name, "widgets": widgets})),
            "layouts": board.saved.iter().map(|layout| json!({"name": layout.name})).collect::<Vec<_>>(),
            "settings": settings.iter().map(|(setting, value)| (setting.key.clone(), value.clone())).chain(edit::read_pieces(catalog, &board.preferences)).map(|(key, value)| (key, value.into())).collect::<Map<_, _>>(),
            "named": settings.iter().map(|(setting, value)| json!({"name": setting.title, "value": label(setting, value)})).collect::<Vec<_>>(),
            "catalogue": {
                "widgets": catalog.kinds.iter().map(|kind| json!({"id": kind.kind, "name": kind.title})).collect::<Vec<_>>(),
                "templates": catalog.templates.iter().map(|one| json!({"id": one.id, "name": one.title})).collect::<Vec<_>>(),
                "styles": catalog.styles(),
            },
            "titles": board.tiles().map(|tile| (tile.id.clone(), title(tile).into())).collect::<Map<_, _>>(),
        })
    }

    pub fn layouts(&self) -> Vec<(String, String)> {
        let state = self.state.lock().unwrap();
        state
            .devices
            .iter()
            .map(|(id, stored)| (id.clone(), stored.name.clone()))
            .collect()
    }

    fn send_to(&self, server: &Server, device: &str, stored: &Stored) {
        server.hub.send(device, self.board_line(device, stored));
    }

    pub fn window(&self, server: &Server, device: &str, op: &Value) -> Result<Value, String> {
        let name = server
            .config
            .read(|settings| {
                settings
                    .devices
                    .iter()
                    .find(|known| known.id == device)
                    .map(|known| known.name.clone())
            })
            .ok_or("That device is not paired")?;
        let done = self.edit(server, device, name, op)?;
        if op["try"] != true {
            server.window.boards_changed();
        }
        Ok(done)
    }

    fn show(&self, server: &Server, state: &mut State, device: &str, page: &str) {
        if server
            .hub
            .send(device, line(json!({"t": "page", "page": page})))
        {
            state.shown.insert(device.to_owned(), page.to_owned());
        }
    }

    fn edit(
        &self,
        server: &Server,
        device: &str,
        name: String,
        op: &Value,
    ) -> Result<Value, String> {
        let kind = op["op"].as_str().unwrap_or_default();
        if kind == "picture.add" {
            let data = op["data"]
                .as_str()
                .and_then(unbase64)
                .ok_or("That is not a picture")?;
            let picture = looks::stored(&data)?;
            let id = files::print(&picture);
            self.files
                .put(device, &id, &picture)
                .map_err(|error| format!("The picture was not saved: {error}"))?;
            return Ok(id.into());
        }
        let has = has(server);
        let apps = (kind == "reset").then(installed).flatten();
        let mut state = self.state.lock().unwrap();
        if kind == "show" {
            let page = op["page"].as_str().unwrap_or_default().to_owned();
            self.show(server, &mut state, device, &page);
            return Ok(Value::Null);
        }
        let known = state.devices.get(device).cloned();
        let mut stored = match &known {
            Some(stored) => stored.clone(),
            None if kind == "copy" => Stored {
                name,
                screen: Screen::of(1333.0, 800.0),
                ..Stored::default()
            },
            None => {
                return Err(
                    "Connect the device once, or copy the layout of another device".to_owned(),
                );
            }
        };
        let before = stored.board.clone();
        let catalog = state
            .catalog
            .clone()
            .ok_or("Connect a device once so Slate knows its widgets")?;
        let after = match kind {
            "export" => {
                return Ok(backup::text(&before, |id| self.files.read(device, id)).into());
            }
            "undo" => {
                let step = state
                    .undo
                    .get_mut(device)
                    .and_then(|steps| steps.pop_if(|step| step.1 == before))
                    .ok_or("There is nothing to undo")?;
                let back = step.0.clone();
                state.redo.entry(device.to_owned()).or_default().push(step);
                back
            }
            "redo" => {
                let step = state
                    .redo
                    .get_mut(device)
                    .and_then(|steps| steps.pop_if(|step| step.0 == before))
                    .ok_or("There is nothing to redo")?;
                let again = step.1.clone();
                state.undo.entry(device.to_owned()).or_default().push(step);
                again
            }
            "import" => {
                if before.preferences.get("locked") == Some(&true.into()) {
                    return Err(edit::LOCKED.to_owned());
                }
                let text = op["board"].as_str().unwrap_or_default();
                let restored = backup::restored(text, &before, &catalog)?;
                for (id, bytes) in &restored.files {
                    self.files
                        .put(device, id, bytes)
                        .map_err(|error| format!("A picture was not saved: {error}"))?;
                }
                restored.board
            }
            "copy" => {
                if before.preferences.get("locked") == Some(&true.into()) {
                    return Err(edit::LOCKED.to_owned());
                }
                let from = op["from"].as_str().unwrap_or_default();
                let source = state
                    .devices
                    .get(from)
                    .ok_or("That device has no layout to copy")?;
                let mut board = source.board.clone();
                match before.preferences.get("kiosk") {
                    Some(kiosk) => board.preferences.insert("kiosk".to_owned(), kiosk.clone()),
                    None => board.preferences.remove("kiosk"),
                };
                if let Some(font) = self.files.read(from, FONT) {
                    self.files
                        .put(device, FONT, &font)
                        .map_err(|error| format!("The font was not copied: {error}"))?;
                }
                board
            }
            _ => {
                let context = Context {
                    catalog: &catalog,
                    has: &has,
                    phone: stored.phone,
                };
                if op["try"] == true {
                    return Ok(edit::tried(&before, op, &context).unwrap_or_default());
                }
                let mut next = edit::apply(&before, op, &context)?;
                if kind == "reset" {
                    next.pages = edit::default_pages(&context, apps.as_deref());
                }
                next
            }
        };
        if after == before {
            return Ok(Value::Null);
        }
        let added = NEW_PAGES
            .contains(&kind)
            .then(|| {
                after
                    .pages
                    .iter()
                    .find(|page| before.pages.iter().all(|known| known.id != page.id))
                    .map(|page| page.id.clone())
            })
            .flatten();
        stored.board = after;
        stored.revision += 1;
        self.keep(device, &stored)?;
        if !matches!(kind, "undo" | "redo") && known.is_some() {
            state.remember(device, (before, stored.board.clone()));
        }
        state.outside.insert(device.to_owned(), stored.revision);
        self.send_to(server, device, &stored);
        state.devices.insert(device.to_owned(), stored);
        if let Some(page) = &added {
            self.show(server, &mut state, device, page);
        }
        Ok(added.map_or(Value::Null, Value::from))
    }
}
