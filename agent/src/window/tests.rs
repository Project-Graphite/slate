use super::{SHARE, State, UNSHARE, pc, serve};
use crate::actions::Actions;
use crate::board::Boards;
use crate::collect::bridge::shelf;
use crate::collect::{program, senses, voice};
use crate::config::{Config, Device};
use crate::hub::Hub;
use crate::identity::Identity;
use crate::input::Held;
use crate::mods::{Mod, Mods};
use crate::registry::{Registry, Run};
use crate::server::Server;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

fn waited(bench: &Bench, seen: impl Fn(&State) -> bool) -> bool {
    let state = bench.server.window.state.lock().unwrap();
    let (state, _) = bench
        .server
        .window
        .changed
        .wait_timeout_while(state, PATIENCE, |state| !seen(state))
        .unwrap();
    seen(&state)
}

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
fn a_change_made_on_the_device_can_be_undone_and_redone() {
    let paired = Paired::new("redo");
    let mut theirs = layout();
    theirs["pages"][0]["name"] = json!("Theirs");
    paired.send(
        TABLET,
        json!({"t": "board.put", "base": 1, "board": theirs}),
    );
    assert_eq!(paired.shown(TABLET)["undo"], true);
    paired.window(json!({"op": "undo"})).unwrap();
    assert_eq!(paired.shown(TABLET)["pages"][0]["name"], "Home");
    assert_eq!(paired.shown(TABLET)["redo"], true);
    paired.window(json!({"op": "redo"})).unwrap();
    assert_eq!(paired.shown(TABLET)["pages"][0]["name"], "Theirs");
    assert_eq!(paired.shown(TABLET)["redo"], false);
    paired.window(json!({"op": "undo"})).unwrap();
    paired
        .window(json!({"op": "page.rename", "page": "a", "name": "Mine"}))
        .unwrap();
    assert!(paired.window(json!({"op": "redo"})).is_err());
}

#[test]
fn a_place_is_tried_without_changing_the_board() {
    let paired = Paired::new("try");
    let before = paired.shown(TABLET);
    let tried = |x: i64| {
        let op = json!({"op": "move", "page": "a", "tile": "c", "x": x, "y": 0, "push": true, "try": true});
        paired.window(op).unwrap()
    };
    assert_eq!(tried(2), json!({"c": {"x": 2, "y": 0, "w": 4, "h": 3}}));
    assert_eq!(tried(9), Value::Null);
    assert_eq!(paired.shown(TABLET), before);
}

#[test]
fn a_page_turned_on_the_device_leaves_the_rest_of_the_window_alone() {
    let paired = Paired::new("turn");
    let counts = || {
        let state = paired.bench.server.window.state.lock().unwrap();
        [state.pc, state.desk, state.turned]
    };
    let before = counts();
    paired.send(TABLET, json!({"t": "desk", "shown": "a"}));
    assert_eq!(counts(), [before[0], before[1], before[2] + 1]);
    paired.send(TABLET, json!({"t": "desk", "shown": "a"}));
    assert_eq!(counts(), [before[0], before[1], before[2] + 1]);
}

#[test]
fn a_setting_the_device_has_no_sensor_for_is_not_offered() {
    let paired = Paired::new("sensors");
    let offered = || {
        let shown = paired.shown(TABLET);
        let settings = shown["settings"].as_array().unwrap();
        settings
            .iter()
            .any(|setting| setting["key"] == "autoBrightness")
    };
    assert!(offered());
    paired.send(
        TABLET,
        json!({"t": "board.join", "board": layout(), "lacks": ["autoBrightness"], "screen": {"width": 1333, "height": 800}}),
    );
    assert!(!offered());
    paired.join(TABLET, layout());
    assert!(offered());
}

#[test]
fn only_the_boards_that_changed_are_sent_again() {
    let mut sent = Vec::new();
    let desks = |second: &str| {
        vec![
            ("one".to_owned(), r#"{"id":"one","name":"A"}"#.to_owned()),
            ("two".to_owned(), second.to_owned()),
        ]
    };
    assert!(serve::unsent(desks(r#"{"id":"two","name":"B"}"#), &mut sent).is_some());
    assert_eq!(
        serve::unsent(desks(r#"{"id":"two","name":"B"}"#), &mut sent),
        None
    );
    assert_eq!(
        serve::unsent(desks(r#"{"id":"two","name":"C"}"#), &mut sent).as_deref(),
        Some(r#"[{"id":"one"},{"id":"two","name":"C"}]"#)
    );
}

#[test]
fn the_screen_is_shared_only_while_the_window_shows_the_board() {
    let bench = Bench::new("watching");
    let tablet = bench.connect();
    serve::start(&bench.server).unwrap();
    assert_eq!(&*tablet.recv_timeout(PATIENCE).unwrap(), SHARE);
    let watch = |on: bool| pc::act(&bench.server, &json!({"do": "screen.watch", "on": on}));
    watch(false).unwrap();
    assert_eq!(&*tablet.recv_timeout(PATIENCE).unwrap(), UNSHARE);
    assert!(!bench.server.window.sharing());
    watch(true).unwrap();
    assert_eq!(&*tablet.recv_timeout(PATIENCE).unwrap(), SHARE);
    assert!(bench.server.window.sharing());
}

#[test]
fn a_rule_that_changes_reaches_the_open_window() {
    let bench = Bench::new("rules");
    bench.server.hub.know("rules");
    serve::start(&bench.server).unwrap();
    let before = bench.server.window.state.lock().unwrap().pc;
    bench.server.hub.publish("rules", &json!({"paused": true}));
    assert!(waited(&bench, |state| state.pc > before));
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
    for id in ["spotify", "sonar", "discord"] {
        server.actions.turn(id, true).unwrap();
    }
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
fn senses_start_off_and_show_what_a_device_notices() {
    let bench = Bench::with("senses", senses::register);
    let server = &bench.server;
    let _lines = bench.connect();
    let ask = |message: Value| server.actions.run(&message, &mut Held::default());
    let on = |state: &Value| {
        let all = state["automations"].as_array().unwrap();
        all.iter()
            .filter(|one| one["on"] == true)
            .map(|one| one["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };

    assert!(ask(json!({"act": "senses.state"})).is_err());
    assert_eq!(
        server.actions.carry_out(
            &json!({"act": "senses.hush", "on": false}),
            &mut Held::default()
        ),
        Ok(Value::Null)
    );

    pc::act(server, &json!({"do": "mod", "id": "senses", "on": true})).unwrap();
    assert!(on(&ask(json!({"act": "senses.state"})).unwrap()).is_empty());
    ask(json!({"act": "senses.enable", "id": "pick-up", "on": true})).unwrap();
    assert!(ask(json!({"act": "senses.enable", "id": "nonsense", "on": true})).is_err());
    ask(json!({"act": "senses.tune", "sensor": "motion", "value": 5})).unwrap();
    assert!(ask(json!({"act": "senses.tune", "sensor": "motion", "value": 6})).is_err());
    ask(json!({
        "act": "senses.report",
        "client": 1,
        "states": ["held"],
        "watching": ["motion"],
        "missing": {"camera": "Allow the camera on the device, under Senses"},
    }))
    .unwrap();
    ask(json!({"act": "senses.heard", "name": "double knock"})).unwrap();
    assert!(ask(json!({"act": "senses.heard", "name": "held"})).is_err());

    let state = ask(json!({"act": "senses.state"})).unwrap();
    assert_eq!(on(&state), ["pick-up"]);
    assert_eq!(state["heard"][0]["title"], "Two knocks on the desk");
    assert_eq!(state["devices"][0]["watching"], json!(["motion"]));
    assert_eq!(state["sensors"][1]["tuned"], 5);

    ask(json!({"act": "senses.none"})).unwrap();
    assert!(on(&ask(json!({"act": "senses.state"})).unwrap()).is_empty());

    let set = |id: &str, setting: &str, value: &str| {
        ask(json!({"act": "senses.set", "id": id, "setting": setting, "value": value}))
    };
    let away = || {
        let state = ask(json!({"act": "senses.state"})).unwrap();
        let all = state["automations"].as_array().unwrap();
        let lock = all.iter().find(|one| one["id"] == "lock").unwrap();
        lock["settings"][0]["value"].clone()
    };
    assert_eq!(away(), "600");
    assert_eq!(
        set("lock", "away", "120"),
        Ok("Lock the PC when I leave: 2 min".into())
    );
    assert_eq!(away(), "120");
    for (id, setting, value) in [
        ("lock", "away", "7"),
        ("lock", "nothing", "120"),
        ("nothing", "away", "120"),
    ] {
        assert!(set(id, setting, value).is_err());
    }
    assert_eq!(away(), "120");
}

#[test]
fn leaving_is_one_switch_that_needs_the_camera_only_while_it_is_on() {
    let bench = Bench::with("leaving", senses::register);
    let server = &bench.server;
    let ask = |message: Value| server.actions.run(&message, &mut Held::default());
    let leaving = || ask(json!({"act": "senses.state"})).unwrap()["leaving"].clone();
    let wants = || senses::wanted(&server.config, &[], 0)["wants"].clone();

    pc::act(server, &json!({"do": "mod", "id": "senses", "on": true})).unwrap();
    assert_eq!(
        (&leaving()["on"], &leaving()["after"]),
        (&json!(false), &json!(30))
    );
    assert_eq!(leaving()["blocked"], Value::Null);
    assert_eq!(wants(), json!([]));
    assert!(ask(json!({"act": "senses.leaving", "after": 7})).is_err());
    ask(json!({"act": "senses.leaving", "on": true, "after": 60})).unwrap();
    ask(json!({"act": "senses.leaving", "part": "lock", "does": false})).unwrap();
    assert_eq!(
        (&leaving()["on"], &leaving()["after"]),
        (&json!(true), &json!(60))
    );
    let lock = leaving()["parts"].as_array().unwrap().clone();
    let lock = lock.iter().find(|part| part["id"] == "lock").unwrap();
    assert_eq!(lock["on"], false);
    assert_eq!(wants(), json!(["camera"]));

    assert!(ask(json!({"act": "senses.rehearse"})).is_err());
    let _lines = bench.connect();
    ask(json!({"act": "senses.rehearse"})).unwrap();
    let stay = json!({"act": "senses.stay"});
    assert!(crate::actions::permit(crate::config::Access::Look, &stay).is_ok());
    ask(stay).unwrap();

    ask(json!({"act": "senses.none"})).unwrap();
    assert_eq!(leaving()["on"], false);
    assert_eq!(wants(), json!([]));
    ask(json!({"act": "senses.leaving", "on": true})).unwrap();
    pc::act(server, &json!({"do": "mod", "id": "senses", "on": false})).unwrap();
    assert_eq!(wants(), json!([]));
}

#[test]
fn a_voice_command_can_be_changed_added_and_switched_off() {
    let bench = Bench::with("voice", voice::register);
    let server = &bench.server;
    let ask = |message: Value| server.actions.run(&message, &mut Held::default());
    let hear = |text: &str| {
        ask(json!({
            "act": "voice.heard",
            "texts": [text],
            "pages": [{"id": "p1", "name": "Home"}, {"id": "p2", "name": "Agents"}],
        }))
    };
    let known = |id: &str| {
        let state = ask(json!({"act": "voice.state"})).unwrap();
        let all = state["commands"].as_array().unwrap();
        all.iter().find(|one| one["id"] == id).cloned()
    };

    assert!(ask(json!({"act": "voice.listen"})).is_err());
    let lines = bench.connect();
    assert!(ask(json!({"act": "voice.listen"})).is_err());
    assert!(lines.try_iter().any(|line| line.contains("\"missing\"")));

    let shown = hear("show agents").unwrap();
    assert_eq!(
        (&shown["did"], &shown["then"][0]["page"]),
        (&json!("Agents"), &json!("p2"))
    );
    assert_eq!(
        hear("what can I say?").unwrap()["then"][0]["key"]["what"],
        "voice.list"
    );
    assert_eq!(hear("shut down").unwrap()["sure"], "Shut down the PC");
    assert_eq!(hear("no").unwrap()["did"], "Cancelled");
    assert!(hear("no").unwrap()["did"].is_null());
    assert_eq!(hear("shut down").unwrap()["sure"], "Shut down the PC");
    ask(json!({"act": "voice.hold", "on": false, "drop": true})).unwrap();
    assert!(hear("no").unwrap()["did"].is_null());
    ask(json!({"act": "voice.keys", "keys": "ctrl+alt+f9"})).unwrap();
    assert!(ask(json!({"act": "voice.keys", "keys": "shift+a"})).is_err());
    ask(json!({"act": "voice.keys", "keys": "ctrl+alt+f10", "dictates": true})).unwrap();
    let state = ask(json!({"act": "voice.state"})).unwrap();
    assert_eq!(state["keys"], "ctrl+alt+f9");
    assert_eq!(state["dictation"], "ctrl+alt+f10");
    assert_eq!(state["model"]["ready"], false);
    assert_eq!(state["keyword"], "");
    ask(json!({"act": "voice.keyword", "keyword": " Slate "})).unwrap();
    assert!(ask(json!({"act": "voice.keyword", "keyword": "ok"})).is_err());
    let keyword = || ask(json!({"act": "voice.state"})).unwrap()["keyword"].clone();
    assert_eq!(keyword(), "slate");
    ask(json!({"act": "voice.keyword", "keyword": ""})).unwrap();
    assert_eq!(keyword(), "");
    assert_eq!(hear("the purple elephant").unwrap()["maybe"], json!([]));
    assert!(hear("  ").is_err());

    ask(json!({"act": "voice.say", "id": "help", "say": ["what now", ""]})).unwrap();
    assert_eq!(known("help").unwrap()["say"], json!(["what now"]));
    assert!(hear("what can I say").unwrap()["did"].is_null());
    assert_eq!(hear("what now").unwrap()["did"], "Voice commands");
    ask(json!({"act": "voice.say", "id": "help", "say": []})).unwrap();
    assert_eq!(known("help").unwrap()["changed"], false);
    assert!(ask(json!({"act": "voice.say", "id": "volume", "say": ["loud"]})).is_err());

    ask(json!({"act": "voice.enable", "id": "help", "on": false})).unwrap();
    assert!(hear("what can I say").unwrap()["did"].is_null());

    let page = json!({"kind": "page", "page": "p1", "label": "Home"});
    let save = |id: &str, say: Value, then: Value| {
        ask(json!({"act": "voice.save", "command": {"id": id, "say": say, "then": then}}))
    };
    assert!(save("", json!([]), json!([page])).is_err());
    assert!(save("", json!(["good morning"]), json!([])).is_err());
    save("", json!(["good morning"]), json!([page])).unwrap();
    let own = ask(json!({"act": "voice.state"})).unwrap()["commands"][0].clone();
    assert_eq!(
        (&own["name"], &own["own"]),
        (&json!("good morning"), &json!(true))
    );
    let done = hear("Good morning!").unwrap();
    assert_eq!(
        (&done["did"], &done["then"][0]["page"]),
        (&json!("good morning"), &json!("p1"))
    );
    let id = own["id"].as_str().unwrap();
    save(id, json!(["morning"]), json!([page])).unwrap();
    assert_eq!(known(id).unwrap()["say"], json!(["morning"]));
    ask(json!({"act": "voice.remove", "id": id})).unwrap();
    assert!(known(id).is_none());

    let heard = || ask(json!({"act": "voice.state"})).unwrap()["heard"].clone();
    assert_eq!(heard()[0]["text"], "Good morning!");
    ask(json!({"act": "voice.clear"})).unwrap();
    assert_eq!(heard(), json!([]));

    pc::act(server, &json!({"do": "mod", "id": "voice", "on": false})).unwrap();
    assert!(hear("show agents").is_err());
}

#[test]
fn a_word_is_added_corrected_and_removed() {
    let bench = Bench::with("words", voice::register);
    let ask = |message: Value| bench.server.actions.run(&message, &mut Held::default());
    let kept = || ask(json!({"act": "dictation.words"})).unwrap()["words"].clone();
    let save = |write: &str, heard: Value, was: &str, sure: bool| {
        ask(
            json!({"act": "dictation.word", "write": write, "heard": heard, "was": was, "sure": sure}),
        )
    };
    assert_eq!(kept(), json!([]));
    assert_eq!(save(" Siobhan ", Value::Null, "", false), Ok(Value::Null));
    assert_eq!(kept(), json!([{"write": "Siobhan", "heard": []}]));
    save(
        "Siobhan",
        json!(["\u{201c}Sayaban's,\u{201d}", " "]),
        "",
        false,
    )
    .unwrap();
    assert_eq!(kept(), json!([{"write": "Siobhan", "heard": ["Sayaban"]}]));
    save("Siobh\u{e1}n", json!(["Sayaban"]), "Siobhan", false).unwrap();
    assert_eq!(
        kept(),
        json!([{"write": "Siobh\u{e1}n", "heard": ["Sayaban"]}])
    );

    assert_eq!(
        save("Nguyen", json!(["when"]), "", false).unwrap()["everyday"],
        true
    );
    assert_eq!(kept().as_array().unwrap().len(), 1);
    save("Nguyen", json!(["when"]), "", true).unwrap();
    assert_eq!(kept()[0]["heard"], json!(["when"]));
    assert!(save(" .", json!([]), "", false).is_err());
    assert!(save(&"a".repeat(101), json!([]), "", false).is_err());

    ask(json!({"act": "dictation.remove", "write": "Nguyen"})).unwrap();
    assert_eq!(kept().as_array().unwrap().len(), 1);
    let done = bench.server.window.state.lock().unwrap().done.clone();
    assert!(!json!(done).to_string().contains("Siobh"));
    assert!(ask(json!({"act": "dictation.learn"})).is_err());
}

#[test]
fn what_the_sensors_read_is_kept_only_where_the_settings_file_says_so() {
    let bench = Bench::with("record", senses::register);
    let server = &bench.server;
    let _lines = bench.connect();
    let ask = |message: Value| server.actions.run(&message, &mut Held::default());
    let sent = json!({"act": "senses.recorded", "client": 1, "lines": "H4sI"});
    let recorded = || ask(json!({"act": "senses.state"})).unwrap()["recorded"].clone();
    let note = |idle: u64| senses::note(&server.hub, &server.config, &senses::Now::default(), idle);

    pc::act(server, &json!({"do": "mod", "id": "senses", "on": true})).unwrap();
    assert!(ask(sent.clone()).is_err());
    note(0);
    assert_eq!(recorded(), 0);
    assert!(ask(json!({"act": "senses.record", "on": true})).is_err());
    let offered = || ask(json!({"act": "senses.state"})).unwrap()["record"].clone();
    assert_eq!(offered(), Value::Null);

    server
        .config
        .update(|settings| {
            settings.senses = serde_json::from_value(json!({"record": true})).unwrap();
        })
        .unwrap();
    assert_eq!(offered(), true);
    assert!(ask(json!({"act": "senses.recorded", "lines": "H4sI"})).is_err());
    ask(sent.clone()).unwrap();
    ask(sent.clone()).unwrap();
    for idle in [0, 1, 60, 61] {
        note(idle);
    }
    let read = |name: &str| {
        fs::read_dir(bench.folder.join("sensed"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_str().unwrap().ends_with(name))
            .map(|path| fs::read(path).unwrap())
            .unwrap()
    };
    assert_eq!(
        read(&format!("-{TABLET}.jsonl.gz")),
        b"\x1f\x8b\x08\x1f\x8b\x08"
    );
    let lines = String::from_utf8(read("-pc.jsonl")).unwrap();
    assert_eq!(
        lines
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["used"].clone())
            .collect::<Vec<_>>(),
        [true, false]
    );
    assert_eq!(recorded(), 6 + lines.len());

    ask(json!({"act": "senses.record", "on": false})).unwrap();
    assert_eq!(offered(), false);
    assert!(ask(sent.clone()).is_err());
    ask(json!({"act": "senses.record", "on": true})).unwrap();
    ask(sent).unwrap();
    ask(json!({"act": "senses.forget"})).unwrap();
    assert_eq!(recorded(), 0);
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
    let mut always = Vec::new();
    let paired = Paired::over(Bench::with("made-up", |registry| {
        registry
            .config
            .update(|settings| settings.switch("calendar", false))
            .unwrap();
        if std::env::var_os("SLATE_MODS").is_some() {
            add_mods(registry, "assistant");
            add_mods(registry, "strata");
        }
        crate::collect::register(registry);
        always = std::mem::take(&mut registry.always);
        let watched = std::mem::take(&mut registry.watched);
        for (_, run) in watched
            .into_iter()
            .filter(|(topic, _)| ["voice", "dictation", "words"].contains(topic))
        {
            let hub = registry.hub.clone();
            thread::spawn(move || run(hub));
        }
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
    if std::env::var_os("SLATE_FIXTURE_FRESH").is_some() {
        server
            .config
            .update(|settings| settings.devices.clear())
            .unwrap();
    }
    if let Ok(port) = std::env::var("SLATE_FIXTURE_PORT") {
        let listener = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
        let server = server.clone();
        thread::spawn(move || server.listen(listener));
        let (hub, config) = (
            paired.bench.server.hub.clone(),
            paired.bench.server.config.clone(),
        );
        let actions = paired.bench.server.actions.clone();
        thread::spawn(move || crate::collect::routines::run(&hub, &config, actions));
    }
    if std::env::var_os("SLATE_MODS").is_some() {
        start_mods(server, always);
    }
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

fn add_mods(registry: &Registry, which: &str) {
    let mods = PathBuf::from(std::env::var_os("SLATE_MODS").expect("SLATE_MODS is a folder"));
    let copied = std::process::Command::new("robocopy")
        .args([
            mods.join(which).as_path(),
            &registry.config.folder().join("mods-next").join(which),
            Path::new("/E"),
        ])
        .output()
        .unwrap();
    assert!(copied.status.code().unwrap() < 8);
    let data = registry.config.folder().join("mods-data").join(which);
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("silent"), "").unwrap();
    shelf::settle(&registry.config);
}

fn start_mods(server: &Arc<Server>, always: Vec<(&'static str, Run)>) {
    let (told, hides) = (server.clone(), server.clone());
    program::open(program::Door {
        told: Box::new(move |device| told.boards.told(device)),
        change: Box::new(|_, _| Err("Nothing is changed here".to_owned())),
        hides: Box::new(move |topic| hides.actions.mods.hides(topic)),
    });
    let mods = server.config.folder().join("mods");
    for (name, run) in always {
        if name == "mods" || mods.join(name).exists() {
            let hub = server.hub.clone();
            thread::spawn(move || run(hub));
        }
    }
}

#[test]
#[ignore = "talks with a built assistant: SLATE_MODS is the folder scripts/mods.ps1 fills, SLATE_ASKED a file of questions"]
fn show_a_conversation() {
    let asked = fs::read_to_string(std::env::var_os("SLATE_ASKED").expect("SLATE_ASKED is a file"));
    let recorded = std::env::var_os("SLATE_RECORDINGS").map(PathBuf::from);
    let mut parts = None;
    let bench = Bench::with("conversation", |registry| {
        add_mods(registry, "assistant");
        crate::collect::register(registry);
        parts = Some((
            std::mem::take(&mut registry.watched),
            std::mem::take(&mut registry.always),
        ));
    });
    let server = &bench.server;
    let (watched, always) = parts.unwrap();
    start_mods(server, always);
    crate::collect::start(
        &server.hub,
        &server.config,
        &server.actions,
        watched,
        Vec::new(),
    );
    let ask = |message: Value| server.actions.run(&message, &mut Held::default());
    let start = Instant::now();
    pc::act(server, &json!({"do": "mods.check", "id": "assistant"})).unwrap();
    println!("ready after {} ms", start.elapsed().as_millis());
    let asked = asked.unwrap();
    let asked = asked.lines().filter(|line| !line.is_empty());
    if let Some(folder) = recorded {
        let real = Config::at(folder.join("slate")).unwrap();
        server
            .config
            .update(|settings| {
                settings.voice =
                    serde_json::from_value(json!({"keyword": "slate", "loud": true})).unwrap();
            })
            .unwrap();
        let told = bench.connect();
        for file in asked {
            let sound = fs::read(folder.join(file)).unwrap();
            let slate = (&*server.hub, &*server.config, TABLET);
            let (since, line) = crate::collect::voice::speak(slate, &told, &real, &sound[44..]);
            println!(
                "{file}\n  {} ms after the last word  {line}",
                since.as_millis()
            );
        }
    } else {
        for text in asked {
            let start = Instant::now();
            let reply = ask(json!({"act": "voice.heard", "texts": [text], "pages": []}));
            println!("{text}\n  {} ms  {reply:?}", start.elapsed().as_millis());
        }
    }
    server.actions.mods.turn("assistant", false).unwrap();
    let mods = bench.folder.join("mods");
    let start = Instant::now();
    while fs::remove_dir_all(&mods).is_err() && start.elapsed() < PATIENCE * 2 {
        thread::sleep(PATIENCE / 20);
    }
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
    assert!(!config.allows("spotify") && config.allows("weather") && !config.allows("usb"));
    for service in actions.services.all() {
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
                .all()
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
            .all(|one| one["words"] == "Off" || one["words"] == "Off. Found on this PC")
    );
    assert!(
        crate::actions::permit(crate::config::Access::Look, &json!({"act": "mods.list"})).is_ok()
    );
    assert!(
        crate::actions::permit(crate::config::Access::Media, &json!({"act": "mods.turn"})).is_err()
    );
    fs::remove_dir_all(folder).unwrap();
}

fn started(name: &str, kept: Option<Value>) -> (std::path::PathBuf, Actions, Arc<Hub>) {
    let folder = std::env::temp_dir().join(format!("slate-apps-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    if let Some(kept) = kept {
        fs::write(folder.join("config.json"), kept.to_string()).unwrap();
    }
    let (actions, hub) = restarted(&folder);
    (folder, actions, hub)
}

fn restarted(folder: &std::path::Path) -> (Actions, Arc<Hub>) {
    let config = Arc::new(Config::at(folder.to_owned()).unwrap());
    let hub = Arc::new(Hub::default());
    let mut registry = Registry::new(hub.clone(), config);
    crate::collect::register(&mut registry);
    (Actions::new(registry), hub)
}

const WELL_KNOWN: [&str; 5] = ["spotify", "sonar", "discord", "obs", "steam"];

#[test]
fn well_known_apps_are_off_on_a_new_install_and_stay_as_they_were_on_an_old_one() {
    for (name, kept, on) in [
        ("known-fresh", None, false),
        ("known-old", Some(json!({"off": []})), true),
    ] {
        let (folder, actions, _) = started(name, kept);
        let allowed = |actions: &Actions| WELL_KNOWN.map(|id| actions.config().allows(id));
        assert_eq!(allowed(&actions), [on; 5], "{name}");
        drop(actions);
        assert_eq!(allowed(&restarted(&folder).0), [on; 5], "{name}");
        fs::remove_dir_all(folder).unwrap();
    }
}

#[test]
fn an_offer_is_short_enough_for_a_phone() {
    let (folder, actions, _) = started("offers-fit", None);
    let mods = actions.mods.all();
    for id in WELL_KNOWN {
        let one = mods.iter().find(|one| one.id == id).unwrap();
        let offer = one.known.unwrap().offer;
        assert!((1..=95).contains(&offer.len()), "{offer}");
    }
    fs::remove_dir_all(folder).unwrap();
}

static LATER: Mod = Mod::new("Test", "later-mod", "Later mod", "", "", &[], &[]).off_at_first();

#[test]
fn a_mod_added_later_is_off_until_it_is_switched_on() {
    let installs = [
        ("later-fresh", None),
        ("later-old", Some(json!({"off": []}))),
        ("later-updated", Some(json!({"introduced": ["lattice"]}))),
    ];
    for (name, kept) in installs {
        let (folder, actions, _) = started(name, kept);
        drop(actions);
        let with_it = || {
            let config = Arc::new(Config::at(folder.clone()).unwrap());
            let mods = Mods::new(Arc::default(), config.clone(), vec![&LATER], Vec::new());
            (mods, config)
        };
        let (mods, config) = with_it();
        assert!(!config.allows("later-mod"), "{name}");
        mods.turn("later-mod", true).unwrap();
        assert!(with_it().1.allows("later-mod"), "{name}");
        fs::remove_dir_all(folder).unwrap();
    }
}
