use super::{SHARE, State, UNSHARE, pc, serve};
use crate::actions::Actions;
use crate::board::Boards;
use crate::collect::{senses, voice};
use crate::config::{Config, Device};
use crate::hub::Hub;
use crate::identity::Identity;
use crate::input::Held;
use crate::local::fake;
use crate::mods::{Health, Mod, Mods, answered, connection_off, standing};
use crate::registry::Registry;
use crate::server::Server;
use serde_json::{Value, json};
use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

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
    for id in ["lattice", "beacon", "strata"] {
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
    let paired = Paired::over(Bench::with("made-up", |registry| {
        registry
            .config
            .update(|settings| settings.switch("calendar", false))
            .unwrap();
        crate::collect::register(registry);
        let watched = std::mem::take(&mut registry.watched);
        for (_, run) in watched
            .into_iter()
            .filter(|(topic, _)| ["voice", "dictation"].contains(topic))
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

fn on(actions: &Actions) -> Vec<&'static str> {
    [
        "agents",
        "lattice",
        "beacon",
        "calendar",
        "strata",
        "stagehand",
    ]
    .into_iter()
    .filter(|id| actions.config().allows(id))
    .collect()
}

#[test]
fn the_other_graphite_apps_are_off_on_a_new_install() {
    let (folder, actions, _) = started("fresh", None);
    assert_eq!(on(&actions), ["agents", "calendar"]);
    drop(actions);
    assert_eq!(on(&restarted(&folder).0), ["agents", "calendar"]);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_update_keeps_the_choices_already_made_for_the_other_apps() {
    let everything = [
        "agents",
        "lattice",
        "beacon",
        "calendar",
        "strata",
        "stagehand",
    ];
    let cases: [(&str, &[&str], &[&str]); 3] = [
        ("nothing-off", &[], &everything),
        (
            "agents-off",
            &["agents"],
            &["calendar", "strata", "stagehand"],
        ),
        (
            "calendar-off",
            &["calendar"],
            &["agents", "lattice", "beacon", "stagehand"],
        ),
    ];
    for (name, off, expected) in cases {
        let (folder, actions, _) = started(name, Some(json!({"off": off})));
        assert_eq!(on(&actions), expected, "{name}");
        drop(actions);
        assert_eq!(on(&restarted(&folder).0), expected, "{name}");
        fs::remove_dir_all(folder).unwrap();
    }
}

#[test]
fn the_old_choices_are_carried_over_only_once() {
    let (folder, actions, _) = started("once", Some(json!({"off": ["agents", "calendar"]})));
    for id in ["lattice", "strata"] {
        actions.turn(id, true).unwrap();
    }
    drop(actions);
    assert_eq!(
        on(&restarted(&folder).0),
        ["lattice", "strata", "stagehand"]
    );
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

fn works(actions: &Actions, hub: &Hub, topic: &'static str, action: &str) -> (bool, bool) {
    hub.watch(1, &json!({ topic: 1000 }));
    (hub.watched(topic), actions.mods.refuses(action).is_none())
}

#[test]
fn each_app_is_switched_without_taking_its_neighbours_with_it() {
    let (folder, actions, hub) = started("apart", Some(json!({})));
    hub.join("a".into(), "Tablet".into(), channel().0);
    let turn = |id: &str, to: bool| actions.turn(id, to).unwrap();
    turn("lattice", false);
    turn("beacon", false);
    assert_eq!(
        works(&actions, &hub, "sessions", "sessions.messages"),
        (true, true)
    );
    assert_eq!(
        works(&actions, &hub, "agents", "agents.snooze"),
        (true, false)
    );
    assert_eq!(
        works(&actions, &hub, "lattice", "lattice.start"),
        (false, false)
    );
    turn("beacon", true);
    turn("agents", false);
    assert_eq!(
        works(&actions, &hub, "agents", "agents.snooze"),
        (true, true)
    );
    assert_eq!(
        works(&actions, &hub, "sessions", "sessions.messages"),
        (false, false)
    );
    turn("beacon", false);
    assert!(!works(&actions, &hub, "agents", "agents.snooze").0);
    turn("calendar", false);
    assert_eq!(
        works(&actions, &hub, "calendar", "strata.done"),
        (true, true)
    );
    assert!(actions.mods.refuses("calendar.sound").is_none());
    turn("calendar", true);
    turn("strata", false);
    assert_eq!(
        works(&actions, &hub, "calendar", "strata.done"),
        (true, false)
    );
    assert!(actions.mods.refuses("agenda.range").is_none());
    assert_eq!(
        actions.mods.refuses("strata.done").unwrap(),
        "Strata is switched off in Slate on the PC"
    );
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_app_says_where_it_stands_and_where_to_get_it() {
    let (folder, actions, _) = started("stands", None);
    let listed = |id: &str| {
        actions
            .mods
            .state(&actions.services)
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["id"] == id)
            .cloned()
            .unwrap()
    };
    for id in ["lattice", "beacon", "strata", "stagehand"] {
        assert_eq!(listed(id)["state"], "off", "{id}");
        assert_eq!(listed(id)["link"], true, "{id}");
        assert!(
            actions.mods.link(id).unwrap().starts_with("https://"),
            "{id}"
        );
    }
    assert!(actions.mods.link("weather").is_err());
    actions.turn("strata", true).unwrap();
    if actions.config().account("strata").is_none() {
        assert_eq!(listed("strata")["state"], "setup");
        assert_eq!(
            listed("strata")["words"],
            "Needs setting up. Add your Strata access token below"
        );
    }
    let said = |health: Health| match health {
        Health::Ready(words) => ("ready", words),
        Health::Setup(words) => ("setup", words),
        Health::Absent(words) => ("absent", words),
        Health::Trouble(words) => ("trouble", words),
    };
    let away = || Err(io::Error::from(io::ErrorKind::NotFound));
    assert_eq!(
        said(standing("Lattice", away(), false)),
        ("setup", "Lattice is not installed on this PC".to_owned())
    );
    assert_eq!(
        said(standing("Lattice", away(), true)),
        (
            "setup",
            "Lattice is installed but not running. Open it on this PC".to_owned()
        )
    );
    assert_eq!(
        said(standing("Lattice", Ok(()), false)),
        ("ready", "Lattice is running".to_owned())
    );
    assert_eq!(
        said(standing("Lattice", Err(io::Error::other("busy")), true)),
        ("trouble", "Lattice did not answer: busy".to_owned())
    );
    for installed in [true, false] {
        assert_eq!(
            said(connection_off("Lattice", away(), installed, || true)),
            (
                "setup",
                "Lattice is running. Switch Slate on in Lattice under Customise > Mods".to_owned()
            )
        );
    }
    assert_eq!(
        said(connection_off("Lattice", away(), true, || false)),
        said(standing("Lattice", away(), true))
    );
    assert_eq!(
        said(connection_off("Lattice", Ok(()), true, || true)),
        ("ready", "Lattice is running".to_owned())
    );
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_app_that_refuses_slate_is_shown_with_its_own_words() {
    let refusal = "Lattice has this app switched off";
    let requests = fake::serve(
        &fake::REFUSING,
        move |_| json!({"ok": false, "error": refusal}),
    );
    let running = Health::Ready("Lattice is running".to_owned());
    let Health::Setup(words) = answered(&fake::REFUSING, running) else {
        panic!("Lattice refused and still counts as connected");
    };
    assert_eq!(words, refusal);
    assert_eq!(requests.recv().unwrap()["op"], "subscribe");
    fake::clear(&fake::REFUSING);
}

#[test]
fn an_app_whose_mod_is_off_is_not_connected_to() {
    let folder = std::env::temp_dir().join(format!("slate-apps-quiet-{}", std::process::id()));
    let config = Arc::new(Config::at(folder.clone()).unwrap());
    config
        .update(|settings| settings.switch("lattice", false))
        .unwrap();
    let requests = fake::serve(&fake::LATTICE, |_| json!({"ok": true, "snapshot": {}}));
    let hub = Arc::new(Hub::default());
    let (out, lines) = channel();
    let id = hub.join("a".into(), "Tablet".into(), out);
    hub.watch(id, &json!({"agents": 1000}));
    let (watched, settings) = (hub.clone(), config.clone());
    thread::spawn(move || {
        fake::LATTICE.run(&watched, &settings, "agents", |_| json!({"running": true}))
    });
    assert!(
        lines
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .contains("false")
    );
    assert!(!fake::LATTICE.running(&config));
    assert!(requests.recv_timeout(Duration::from_millis(500)).is_err());
    config
        .update(|settings| settings.switch("lattice", true))
        .unwrap();
    assert_eq!(
        requests.recv_timeout(Duration::from_secs(5)).unwrap()["op"],
        "subscribe"
    );
    fake::clear(&fake::LATTICE);
    fs::remove_dir_all(folder).unwrap();
}
