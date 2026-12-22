use super::{SHARE, UNSHARE, pc, serve};
use crate::actions::Actions;
use crate::board::Boards;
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
use std::sync::mpsc::{Receiver, Sender, channel};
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

fn catalogue() -> Value {
    serde_json::from_str(include_str!("../board/catalogue.test.json")).unwrap()
}

fn said(lines: &Receiver<Arc<str>>, kind: &str) -> Value {
    loop {
        let line = lines.recv_timeout(PATIENCE).unwrap();
        let message: Value = serde_json::from_str(&line).unwrap();
        if message["t"] == kind {
            return message;
        }
    }
}

fn layout() -> Value {
    json!({
        "preferences": {"kiosk": true, "newToThePc": 1},
        "pages": [{"id": "a", "name": "Home", "icon": "pic:abc", "tiles": [
            {"id": "c", "kind": "CLOCK", "x": 0, "y": 0, "w": 4, "h": 3},
        ]}],
    })
}

struct Paired {
    bench: Bench,
    out: Sender<Arc<str>>,
    lines: Receiver<Arc<str>>,
    client: u64,
}

impl Paired {
    fn new(name: &str) -> Self {
        Self::over(Bench::new(name))
    }

    fn over(bench: Bench) -> Self {
        let (out, lines) = channel();
        let client =
            bench
                .server
                .hub
                .join(TABLET.to_owned(), "Desk tablet".to_owned(), out.clone());
        let paired = Self {
            bench,
            out,
            lines,
            client,
        };
        paired.send(
            TABLET,
            json!({"t": "catalogue", "hash": "one", "version": 1, "catalogue": catalogue()}),
        );
        paired.join(TABLET, layout());
        paired
    }

    fn send(&self, device: &str, message: Value) {
        let server = &self.bench.server;
        let device = server
            .config
            .read(|settings| {
                settings
                    .devices
                    .iter()
                    .find(|known| known.id == device)
                    .cloned()
            })
            .unwrap();
        server.boards.received(server, &device, message, &self.out);
    }

    fn join(&self, device: &str, board: Value) {
        self.send(
            device,
            json!({"t": "board.join", "board": board, "fresh": false, "phone": false, "screen": {"width": 1333, "height": 800}}),
        );
    }

    fn window(&self, op: Value) -> Result<Value, String> {
        let server = &self.bench.server;
        server.boards.window(server, TABLET, &op)
    }

    fn shown(&self, device: &str) -> Value {
        let server = &self.bench.server;
        server.boards.document(server, device)
    }
}

const DOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

#[test]
fn the_first_contact_keeps_the_devices_board_and_asks_for_its_pictures() {
    let paired = Paired::new("first");
    let board = said(&paired.lines, "board");
    assert_eq!(board["revision"], 1);
    assert_eq!(board["board"], layout());
    assert_eq!(said(&paired.lines, "file.need")["id"], "abc");
    paired.send(
        TABLET,
        json!({"t": "file.put", "id": "abc", "data": "AQID"}),
    );
    paired.send(TABLET, json!({"t": "file.want", "id": "abc"}));
    assert_eq!(said(&paired.lines, "file")["data"], "AQID");

    paired.join(TABLET, json!({"pages": [{"name": "Another", "tiles": []}]}));
    let again = said(&paired.lines, "board");
    assert_eq!(again["board"], layout());
    assert_eq!(again["files"]["abc"].as_str().unwrap().len(), 20);
}

#[test]
fn when_both_changed_the_pc_wins() {
    let paired = Paired::new("conflict");
    said(&paired.lines, "board");
    paired
        .window(json!({"op": "page.rename", "page": "a", "name": "Mine"}))
        .unwrap();
    assert_eq!(said(&paired.lines, "board")["revision"], 2);

    let mut theirs = layout();
    theirs["pages"][0]["name"] = json!("Theirs");
    paired.send(
        TABLET,
        json!({"t": "board.put", "base": 1, "board": theirs}),
    );
    assert_eq!(
        said(&paired.lines, "board")["board"]["pages"][0]["name"],
        "Mine"
    );

    paired.send(
        TABLET,
        json!({"t": "board.put", "base": 2, "board": theirs}),
    );
    assert_eq!(said(&paired.lines, "board.kept")["revision"], 3);
    theirs["pages"][0]["name"] = json!("Theirs again");
    paired.send(
        TABLET,
        json!({"t": "board.put", "base": 2, "board": theirs}),
    );
    assert_eq!(said(&paired.lines, "board.kept")["revision"], 4);
    assert_eq!(paired.shown(TABLET)["pages"][0]["name"], "Theirs again");
}

#[test]
fn the_window_edits_with_no_device_connected() {
    let paired = Paired::new("away");
    let server = &paired.bench.server;
    server.hub.leave(paired.client);
    paired
        .window(json!({"op": "page.rename", "page": "a", "name": "Desk"}))
        .unwrap();
    let added = paired
        .window(json!({"op": "page.add", "after": "a", "name": "Second"}))
        .unwrap();
    assert_eq!(paired.shown(TABLET)["pages"][1]["id"], added);
    let picture = paired
        .window(json!({"op": "picture.add", "data": DOT}))
        .unwrap();
    paired
        .window(json!({"op": "wallpaper", "value": picture}))
        .unwrap();
    assert!(
        paired
            .window(json!({"op": "picture.add", "data": "AQID"}))
            .is_err()
    );
    let backup = paired.window(json!({"op": "export"})).unwrap();
    assert!(backup.as_str().unwrap().contains(picture.as_str().unwrap()));
    paired
        .window(json!({"op": "page.delete", "page": added}))
        .unwrap();
    assert_eq!(paired.shown(TABLET)["undo"], true);
    paired.window(json!({"op": "undo"})).unwrap();
    assert_eq!(paired.shown(TABLET)["pages"].as_array().unwrap().len(), 2);
    paired
        .window(json!({"op": "page.delete", "page": added}))
        .unwrap();
    paired
        .window(json!({"op": "import", "board": backup}))
        .unwrap();
    assert_eq!(paired.shown(TABLET)["pages"].as_array().unwrap().len(), 2);
    assert_eq!(
        paired.window(json!({"op": "import", "board": "nonsense"})),
        Err("That file is not a Slate layout".to_owned())
    );

    let kept = Boards::new(&paired.bench.folder);
    assert_eq!(kept.document(server, TABLET)["pages"][0]["name"], "Desk");
}

#[test]
fn a_new_device_can_start_from_another_devices_layout() {
    let paired = Paired::new("copy");
    let server = &paired.bench.server;
    server
        .config
        .update(|settings| {
            settings.devices.push(Device {
                id: "new".to_owned(),
                name: "Phone".to_owned(),
                token_hash: String::new(),
                access: Default::default(),
            });
        })
        .unwrap();
    paired.join("new", json!({"pages": [{"name": "Empty"}]}));
    server
        .boards
        .window(server, "new", &json!({"op": "copy", "from": TABLET}))
        .unwrap();
    let copied = paired.shown("new");
    assert_eq!(copied["pages"][0]["name"], "Home");
    let kiosk = copied["settings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|setting| setting["key"] == "kiosk")
        .unwrap();
    assert_eq!(kiosk["value"], "false");
}

#[test]
fn a_broken_board_file_gives_the_previous_version() {
    let paired = Paired::new("broken");
    paired
        .window(json!({"op": "page.rename", "page": "a", "name": "Second"}))
        .unwrap();
    let boards = paired.bench.folder.join("boards");
    fs::write(boards.join(format!("{TABLET}.json")), "{half").unwrap();
    let kept = Boards::new(&paired.bench.folder);
    assert_eq!(
        kept.document(&paired.bench.server, TABLET)["pages"][0]["name"],
        "Home"
    );
    assert!(boards.join(format!("{TABLET}.unreadable")).exists());
}

#[test]
fn an_edit_from_the_page_reaches_the_device() {
    let paired = Paired::new("http");
    let (url, _) = serve::start(&paired.bench.server).unwrap();
    let (address, target) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let first = whole(
        address,
        &format!("GET /{target} HTTP/1.1\r\nHost: {address}\r\n\r\n"),
    );
    let secret = first
        .split("slate=")
        .nth(1)
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let post = |body: Value| {
        let body = body.to_string();
        whole(
            address,
            &format!(
                "POST /desk HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: slate={secret}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    };
    said(&paired.lines, "board");
    let done =
        post(json!({"device": TABLET, "op": {"op": "page.rename", "page": "a", "name": "New"}}));
    assert!(done.ends_with(r#"{"ok":true,"v":null}"#), "{done}");
    assert_eq!(
        said(&paired.lines, "board")["board"]["pages"][0]["name"],
        "New"
    );
    let refused = post(json!({"device": TABLET, "op": {"op": "page.delete", "page": "a"}}));
    assert!(refused.contains("The last page stays"), "{refused}");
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

#[test]
#[ignore = "serves the window with made-up data for a browser to look at"]
fn serve_made_up_data() {
    let paired = Paired::over(Bench::with("made-up", |registry| {
        registry
            .config
            .update(|settings| settings.switch("calendar", false))
            .unwrap();
        crate::collect::register(registry);
    }));
    let server = &paired.bench.server;
    server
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
            settings.devices.push(Device {
                id: "new".to_owned(),
                name: "Phone".to_owned(),
                token_hash: String::new(),
                access: Default::default(),
            });
        })
        .unwrap();
    paired.window(json!({"op": "reset"})).unwrap();
    let (url, _) = serve::start(server).unwrap();
    println!("open {url}");
    std::io::stdout().flush().unwrap();
    if std::env::var_os("SLATE_FIXTURE_AWAY").is_some() {
        server.hub.leave(paired.client);
    }
    server
        .window
        .record("system", &Ok(json!("The PC is locked")));
    server.window.record(
        "capture.clip",
        &Err("Instant replay is off, so there is nothing to save".to_owned()),
    );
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
