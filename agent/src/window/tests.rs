use super::{SHARE, UNSHARE, pc, serve};
use crate::actions::Actions;
use crate::config::{Config, Device};
use crate::hub::Hub;
use crate::identity::Identity;
use crate::input::Held;
use crate::registry::Registry;
use crate::server::Server;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

const TABLET: &str = "0123456789abcdef";
const PATIENCE: Duration = Duration::from_secs(5);

struct Bench {
    server: Arc<Server>,
    folder: PathBuf,
}

impl Bench {
    fn new(name: &str) -> Self {
        Self::with(name, |_| ())
    }

    fn with(name: &str, register: impl FnOnce(&mut Registry)) -> Self {
        let folder =
            std::env::temp_dir().join(format!("slate-window-{name}-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        config
            .update(|settings| {
                settings.devices.push(Device {
                    id: TABLET.to_owned(),
                    name: "Desk tablet".to_owned(),
                    token_hash: String::new(),
                    access: Default::default(),
                });
            })
            .unwrap();
        let hub = Arc::new(Hub::default());
        let mut registry = Registry::new(hub.clone(), config.clone());
        register(&mut registry);
        let actions = Arc::new(Actions::new(registry));
        let identity = Identity::load(&folder).unwrap();
        Self {
            server: Arc::new(Server::new(hub, config, actions, identity).unwrap()),
            folder,
        }
    }

    fn connect(&self) -> Receiver<Arc<str>> {
        let (out, lines) = channel();
        self.server
            .hub
            .join(TABLET.to_owned(), "Desk tablet".to_owned(), out);
        lines
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn send(address: &str, request: &str) -> TcpStream {
    let mut socket = TcpStream::connect(address).unwrap();
    socket.set_read_timeout(Some(PATIENCE)).unwrap();
    socket.write_all(request.as_bytes()).unwrap();
    socket
}

fn whole(address: &str, request: &str) -> String {
    let mut reply = String::new();
    send(address, request).read_to_string(&mut reply).unwrap();
    reply
}

#[test]
fn the_window_is_served_to_one_page_and_closed_after_it() {
    let bench = Bench::new("serve");
    let tablet = bench.connect();
    let (url, shown) = serve::start(&bench.server).unwrap();
    assert!(!shown);
    assert_eq!(&*tablet.recv_timeout(PATIENCE).unwrap(), SHARE);
    let (address, target) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let get = |target: &str, cookie: &str| {
        format!("GET /{target} HTTP/1.1\r\nHost: {address}\r\n{cookie}\r\n")
    };

    let first = whole(address, &get(target, ""));
    assert!(first.starts_with("HTTP/1.1 303"), "{first}");
    assert!(first.contains("HttpOnly; SameSite=Strict"));
    assert!(first.contains("default-src 'none'"));
    assert!(whole(address, &get(target, "")).starts_with("HTTP/1.1 403"));
    let secret = first
        .split("slate=")
        .nth(1)
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let cookie = format!("Cookie: slate={secret}\r\n");
    assert!(whole(address, &get("", &cookie)).contains("<title>Slate</title>"));
    assert!(whole(address, &get("missing", &cookie)).starts_with("HTTP/1.1 404"));

    let mut events = send(address, &get("events", &cookie));
    let mut heard = String::new();
    let mut chunk = [0; 4096];
    while !heard.contains("event: desk") {
        let length = events.read(&mut chunk).unwrap();
        heard.push_str(&String::from_utf8_lossy(&chunk[..length]));
    }
    assert!(heard.contains("event: pc") && heard.contains("Desk tablet"));
    assert!(bench.server.window.sharing());

    drop(events);
    assert_eq!(&*tablet.recv_timeout(PATIENCE * 3).unwrap(), UNSHARE);
}

#[test]
fn edits_go_to_the_tablet_and_its_answer_comes_back() {
    let bench = Bench::new("edit");
    let window = &bench.server.window;
    let hub = &bench.server.hub;
    let op = json!({"op": "undo"});
    assert!(
        window
            .edit(hub, TABLET, &op)
            .unwrap_err()
            .contains("not connected")
    );

    let lines = bench.connect();
    window.received(TABLET, json!({"t": "desk", "desk": {"shown": "early"}}));
    assert!(window.state.lock().unwrap().desks.is_empty());

    serve::start(&bench.server).unwrap();
    let server = bench.server.clone();
    thread::spawn(move || {
        for line in lines {
            let message: Value = serde_json::from_str(&line).unwrap();
            if message["t"] != "edit" {
                continue;
            }
            let mut reply =
                json!({"t": "desk", "id": message["id"], "desk": {"shown": "home"}, "board": "{}"});
            if message["op"]["op"] == "move" {
                reply["error"] = json!("It does not fit there");
            }
            server.window.received(TABLET, reply);
        }
    });
    assert_eq!(window.edit(hub, TABLET, &op).unwrap(), "{}");
    assert_eq!(
        window
            .edit(hub, TABLET, &json!({"op": "move"}))
            .unwrap_err(),
        "It does not fit there"
    );
    let kept = fs::read_to_string(bench.folder.join("desk.json")).unwrap();
    assert!(kept.contains(r#""shown":"home""#), "{kept}");
}

#[test]
fn a_feature_that_is_off_is_quiet_and_refuses() {
    let bench = Bench::new("features");
    let server = &bench.server;
    let lines = bench.connect();
    server.hub.watch(1, &json!({"off": 1000, "spotify": 1000}));
    assert!(
        lines
            .recv_timeout(PATIENCE)
            .unwrap()
            .contains(r#""actions":[]"#)
    );
    let turn = |id: &str, on: bool| pc::act(server, &json!({"do": "mod", "id": id, "on": on}));
    let ask = |act: &str| {
        server
            .actions
            .run(&json!({"act": act}), &mut Held::default())
    };

    assert_eq!(turn("spotify", false), Ok(json!("")));
    let told = lines.recv_timeout(PATIENCE).unwrap();
    assert!(told.contains(r#""topics":["spotify"]"#), "{told}");
    assert!(
        lines
            .recv_timeout(PATIENCE)
            .unwrap()
            .contains(r#""v":null"#)
    );
    assert!(!server.hub.watched("spotify"));
    assert_eq!(
        ask("spotify.wipe"),
        Err("Spotify is switched off in Slate on the PC".to_owned())
    );
    assert!(
        fs::read_to_string(bench.folder.join("config.json"))
            .unwrap()
            .contains("spotify")
    );

    turn("spotify", true).unwrap();
    assert!(server.hub.watched("spotify"));
    assert!(ask("spotify.wipe").unwrap_err().contains("unknown"));
    assert!(turn("nothing", false).is_err());
}

#[test]
fn only_what_happened_is_logged() {
    let bench = Bench::new("log");
    let window = &bench.server.window;
    window.record("audio.volume", &Ok(Value::Null));
    window.record("apps", &Ok(json!([])));
    window.record("icon", &Ok(json!("iVBOR")));
    window.record("system", &Ok(json!("The PC is locked")));
    window.record("keys", &Err("Windows refused".to_owned()));
    let done = window.state.lock().unwrap().done.clone();
    assert_eq!(done.len(), 2);
    assert_eq!(
        (&done[0]["ok"], &done[1]["said"]),
        (&json!(false), &json!("The PC is locked"))
    );
}

fn apply(desk: &mut Value, op: &Value) -> Option<&'static str> {
    let page = desk["pages"]
        .as_array()
        .unwrap()
        .iter()
        .position(|page| page["id"] == op["page"]);
    match op["op"].as_str().unwrap() {
        "show" => desk["shown"] = op["page"].clone(),
        "setting" => {
            for setting in desk["settings"].as_array_mut().unwrap() {
                if setting["key"] == op["key"] {
                    setting["value"] = op["value"].clone();
                }
            }
        }
        "page.rename" => desk["pages"][page?]["name"] = op["name"].clone(),
        "page.icon" => desk["pages"][page?]["icon"] = op["icon"].clone(),
        kind @ ("move" | "resize" | "option" | "key.put") => {
            let tiles = desk["pages"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .flat_map(|page| page["tiles"].as_array_mut().unwrap());
            for tile in tiles.filter(|tile| tile["id"] == op["tile"]) {
                match kind {
                    "move" => (tile["x"], tile["y"]) = (op["x"].clone(), op["y"].clone()),
                    "resize" => (tile["w"], tile["h"]) = (op["w"].clone(), op["h"].clone()),
                    "option" => {
                        tile["values"][op["key"].as_str().unwrap()] = op["value"].clone();
                    }
                    _ => {
                        let keys = tile["keys"].as_array_mut().unwrap();
                        let mut key = op["key"].clone();
                        if key["id"].is_null() {
                            key["id"] = json!(format!("made-{}", keys.len()));
                            keys.push(key);
                        } else if let Some(known) =
                            keys.iter_mut().find(|known| known["id"] == key["id"])
                        {
                            *known = key;
                        }
                    }
                }
            }
        }
        _ => return Some("The made-up tablet cannot do that"),
    }
    desk["undo"] = json!(true);
    None
}

#[test]
#[ignore = "serves the window with made-up data for a browser to look at"]
fn serve_made_up_data() {
    let bench = Bench::with("made-up", |registry| {
        registry
            .config
            .update(|settings| settings.switch("calendar", false))
            .unwrap();
        crate::collect::register(registry);
    });
    bench
        .server
        .config
        .update(|settings| {
            settings.commands.insert(
                "Backup".to_owned(),
                crate::config::Command {
                    path: r"C:\Tools\backup.exe".to_owned(),
                    args: vec!["--fast".to_owned()],
                    ..Default::default()
                },
            );
        })
        .unwrap();
    let lines = bench.connect();
    let (url, _) = serve::start(&bench.server).unwrap();
    println!("open {url}");
    std::io::stdout().flush().unwrap();
    let server = bench.server.clone();
    thread::spawn(move || {
        let mut desk: Value = serde_json::from_str(include_str!("fixture.json")).unwrap();
        server
            .window
            .received(TABLET, json!({"t": "desk", "desk": desk}));
        server
            .window
            .record("system", &Ok(json!("The PC is locked")));
        server.window.record(
            "capture.clip",
            &Err("Instant replay is off, so there is nothing to save".to_owned()),
        );
        for line in lines {
            let message: Value = serde_json::from_str(&line).unwrap();
            if message["t"] == "edit" {
                let error = apply(&mut desk, &message["op"]);
                server.window.received(
                    TABLET,
                    json!({"t": "desk", "id": message["id"], "desk": desk, "error": error, "board": "{}"}),
                );
            }
        }
    });
    let seconds = std::env::var("SLATE_FIXTURE_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(300);
    thread::sleep(Duration::from_secs(seconds));
}

#[test]
fn every_service_belongs_to_one_mod_and_a_mod_that_is_off_offers_nothing() {
    let folder = std::env::temp_dir().join(format!("slate-window-mods-{}", std::process::id()));
    let config = Arc::new(Config::at(folder.clone()).unwrap());
    config
        .update(|settings| settings.switch("calendar", false))
        .unwrap();
    let hub = Arc::new(Hub::default());
    let mut registry = Registry::new(hub.clone(), config.clone());
    crate::collect::register(&mut registry);
    let actions = Actions::new(registry);
    assert!(!config.allows("approvals") && config.allows("docker") && !config.allows("usb"));
    for service in &actions.services.all {
        let owners = actions
            .mods
            .all()
            .iter()
            .filter(|one| one.services.contains(&service.id))
            .count();
        assert_eq!(
            owners,
            usize::from(service.id != "updates"),
            "{}",
            service.id
        );
        assert_eq!(
            actions
                .services
                .all
                .iter()
                .filter(|other| other.id == service.id)
                .count(),
            1,
            "{}",
            service.id
        );
    }
    for one in actions.mods.all() {
        actions.turn(one.id, false).unwrap();
    }
    for one in actions.mods.all() {
        for topic in one.topics {
            hub.watch(1, &json!({ *topic: 1000 }));
            assert!(!hub.watched(topic), "{topic}");
        }
        for action in one.actions {
            let refused = actions
                .run(&json!({"act": action}), &mut Held::default())
                .unwrap_err();
            assert!(
                refused.ends_with("is switched off in Slate on the PC"),
                "{action}: {refused}"
            );
        }
    }
    let listed = actions
        .run(&json!({"act": "mods.list"}), &mut Held::default())
        .unwrap();
    assert!(
        listed
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one["words"] == "Off")
    );
    assert!(
        crate::actions::permit(crate::config::Access::Look, &json!({"act": "mods.list"})).is_ok()
    );
    assert!(
        crate::actions::permit(crate::config::Access::Media, &json!({"act": "mods.turn"})).is_err()
    );
    fs::remove_dir_all(folder).unwrap();
}
