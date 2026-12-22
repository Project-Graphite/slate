use super::store::Store;
use crate::actions::{Actions, family};
use crate::config::Config;
use crate::hub::Hub;
use crate::identity::{Identity, tls_config};
use crate::input::Held;
use crate::mods::Health;
use crate::registry::Registry;
use crate::server::{Server, hex, is_local, random};
use crate::services::{Account, Ask, Field, Service};
use crate::window::http::{self, Request};
use crate::{apps, log};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const PORT: u16 = 47_831;
const BODY: usize = 64 * 1024;
const PATIENCE: Duration = Duration::from_secs(10);
const OPEN: usize = 8;
const BURST: f64 = 30.0;
const PER_SECOND: f64 = 5.0;
const WRONG: usize = 10;
const MINUTE: Duration = Duration::from_secs(60);
const SHORTEST: usize = 16;

static SERVER: OnceLock<Arc<Server>> = OnceLock::new();
static TROUBLE: Mutex<String> = Mutex::new(String::new());

pub static SERVICE: Service = Service {
    id: "webhooks",
    name: "Webhooks",
    about: "Lets your own scripts send values and messages to the tablet",
    group: "Web",
    help: "Off until switched on. Every request needs the token. Examples are below",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "on",
            title: "Accept requests from this PC",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "network",
            title: "Accept requests from the home network too, over HTTPS",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "port",
            title: "the port",
            ask: Ask::Text("47831. The home network uses the next one"),
            needed: false,
        },
        Field {
            key: "actions",
            title: "Actions a request may run, one per line",
            ask: Ask::Lines("Nothing. For example media.toggle or sonar.*"),
            needed: false,
        },
        Field {
            key: "token",
            title: "your own token",
            ask: Ask::Secret("Slate makes one"),
            needed: false,
        },
    ],
    topics: &[],
    check,
};

pub fn permitted(rules: &[&str], action: &str) -> bool {
    rules.iter().any(|rule| {
        rule.strip_suffix('*')
            .filter(|start| start.ends_with('.'))
            .map_or(*rule == action, |start| action.starts_with(start))
    })
}

pub fn health(actions: &Actions) -> Health {
    let listening = actions
        .config()
        .account(SERVICE.id)
        .is_some_and(|account| account.on("on") || account.on("network"));
    let trouble = TROUBLE.lock().unwrap().clone();
    match (listening, trouble.is_empty()) {
        (false, _) => Health::Setup("Not listening yet".to_owned()),
        (true, true) => Health::Ready("Listening".to_owned()),
        (true, false) => Health::Trouble(trouble),
    }
}

fn port(account: &Account) -> Result<u16, String> {
    match account.text("port") {
        "" => Ok(PORT),
        written => written
            .parse()
            .ok()
            .filter(|port| (1_024..u16::MAX).contains(port))
            .ok_or_else(|| "The port is a number from 1024 to 65534".to_owned()),
    }
}

fn token(account: &Account) -> Result<String, String> {
    match account.secret("token") {
        Some(token) if token.len() < SHORTEST => Err(format!(
            "Your own token needs at least {SHORTEST} characters"
        )),
        Some(token) => Ok(token),
        None => renew(account),
    }
}

fn renew(account: &Account) -> Result<String, String> {
    let token = hex(&random::<24>().map_err(|error| error.to_string())?);
    account.keep_secret("token", &token)?;
    Ok(token)
}

fn check(account: &Account) -> Result<String, String> {
    let port = port(account)?;
    if !account.on("on") {
        return Ok("Webhooks are off".to_owned());
    }
    token(account)?;
    Ok(format!("Listening on 127.0.0.1:{port} in a moment"))
}

struct Gate {
    left: f64,
    refilled: Instant,
    wrong: VecDeque<Instant>,
}

impl Gate {
    fn new() -> Self {
        Self {
            left: BURST,
            refilled: Instant::now(),
            wrong: VecDeque::new(),
        }
    }

    fn pass(&mut self, now: Instant) -> bool {
        let waited = now.saturating_duration_since(self.refilled).as_secs_f64();
        self.left = (self.left + waited * PER_SECOND).min(BURST);
        self.refilled = now;
        while self
            .wrong
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) > MINUTE)
        {
            self.wrong.pop_front();
        }
        if self.wrong.len() >= WRONG || self.left < 1.0 {
            return false;
        }
        self.left -= 1.0;
        true
    }
}

fn same(given: &str, token: &str) -> bool {
    let (given, token) = (
        crate::identity::sha256(given.as_bytes()),
        crate::identity::sha256(token.as_bytes()),
    );
    given
        .iter()
        .zip(token)
        .fold(0, |differs, (a, b)| differs | (a ^ b))
        == 0
}

struct Door<'a> {
    hub: &'a Hub,
    store: &'a Store,
    token: &'a str,
    allowed: Vec<&'a str>,
    host: Option<String>,
    run: &'a dyn Fn(Value) -> Result<Value, String>,
}

type Reply = (&'static str, Value);

fn refuse(status: &'static str, why: impl Into<String>) -> Reply {
    (status, json!({"ok": false, "error": why.into()}))
}

fn done(said: Result<impl Into<Value>, String>) -> Reply {
    match said {
        Ok(said) => ("200 OK", json!({"ok": true, "message": said.into()})),
        Err(why) => refuse("400 Bad Request", why),
    }
}

fn decoded(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'+' => out.push(b' '),
            b'%' => {
                let pair = [bytes.next(), bytes.next()];
                let number = pair
                    .into_iter()
                    .collect::<Option<Vec<_>>>()
                    .and_then(|pair| u8::from_str_radix(std::str::from_utf8(&pair).ok()?, 16).ok());
                out.extend(number.or(Some(b'%')));
            }
            other => out.push(other),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Door<'_> {
    fn answer(&self, request: &Request, gate: &Mutex<Gate>) -> Reply {
        if !gate.lock().unwrap().pass(Instant::now()) {
            return refuse("429 Too Many Requests", "Too many requests. Wait a minute");
        }
        let site = request.header("sec-fetch-site");
        if request.method == "OPTIONS"
            || request.header("origin").is_some()
            || site.is_some_and(|site| site != "none")
        {
            return refuse("403 Forbidden", "Web pages may not call Slate");
        }
        if let Some(host) = &self.host {
            let named = request.header("host").unwrap_or_default();
            if !named.eq_ignore_ascii_case(host)
                && !named.eq_ignore_ascii_case(&host.replace("127.0.0.1", "localhost"))
            {
                return refuse("403 Forbidden", "Call Slate by 127.0.0.1 or localhost");
            }
        }
        let (path, query) = request
            .target
            .split_once('?')
            .unwrap_or((&request.target, ""));
        let asked = |name: &str| {
            query
                .split('&')
                .filter_map(|pair| pair.split_once('='))
                .find(|(key, _)| *key == name)
                .map(|(_, value)| decoded(value))
        };
        let given = request
            .header("authorization")
            .and_then(|header| header.strip_prefix("Bearer "))
            .map(str::to_owned)
            .or_else(|| asked("token"));
        if !given.is_some_and(|given| same(&given, self.token)) {
            gate.lock().unwrap().wrong.push_back(Instant::now());
            return refuse("401 Unauthorized", "The token is missing or wrong");
        }
        if request.body.len() > BODY {
            return refuse("413 Content Too Large", "That is more than 64 KB");
        }
        let body = serde_json::from_slice::<Value>(&request.body).unwrap_or_else(|_| {
            String::from_utf8_lossy(&request.body)
                .trim()
                .to_owned()
                .into()
        });
        let parts = path.trim_matches('/').split('/').collect::<Vec<_>>();
        match (request.method.as_str(), parts.as_slice()) {
            ("GET", ["push"]) => ("200 OK", self.store.pushed()),
            ("POST" | "PUT", ["push", key]) => {
                let body = asked("value").map_or(body, Value::from);
                if body == "" {
                    return refuse("400 Bad Request", "Send a value in the body");
                }
                let ttl = asked("ttl").and_then(|ttl| ttl.parse().ok());
                done(self.store.push(key, &body, ttl))
            }
            ("DELETE", ["push", key]) => done(self.store.remove(key)),
            ("POST", ["notify"]) => {
                let message = if body.is_object() {
                    body
                } else {
                    json!({"text": body})
                };
                done(
                    self.store
                        .notify(&message)
                        .map(|said| match &message["page"] {
                            Value::Null => said,
                            page => {
                                format!("{said}. {}", self.turn(page).unwrap_or_else(|why| why))
                            }
                        }),
                )
            }
            ("POST", ["page"]) => {
                let page = ["page", "name", "number"]
                    .iter()
                    .map(|key| &body[*key])
                    .find(|value| !value.is_null())
                    .unwrap_or(&body);
                done(self.turn(&asked("page").map_or_else(|| page.clone(), Value::from)))
            }
            ("POST", ["act"]) => self.act(body),
            ("POST", ["refresh"]) => {
                self.hub.refresh();
                (
                    "200 OK",
                    json!({"ok": true, "message": "Reading everything again"}),
                )
            }
            _ => refuse("404 Not Found", "There is nothing at that address"),
        }
    }

    fn turn(&self, page: &Value) -> Result<String, String> {
        let page = match page {
            Value::String(page) => page.trim().to_owned(),
            Value::Number(number) => number.to_string(),
            _ => String::new(),
        };
        if page.is_empty() {
            return Err("Name a page, give its number, or say next or prev".to_owned());
        }
        if self.hub.devices().is_empty() {
            return Err("No tablet is connected".to_owned());
        }
        self.hub
            .broadcast(format!("{}\n", json!({"t": "page", "page": page})).into());
        Ok(format!("Asked the tablet to show {page}"))
    }

    fn act(&self, mut body: Value) -> Reply {
        let action = body["act"].as_str().unwrap_or_default().to_owned();
        if !permitted(&self.allowed, &action) {
            return refuse(
                "403 Forbidden",
                "That action is not on the list in Slate under Webhooks",
            );
        }
        if let Some(message) = body.as_object_mut() {
            for private in ["ask", "client", "tell", "t"] {
                message.remove(private);
            }
        }
        match (self.run)(body) {
            Ok(value) => ("200 OK", json!({"ok": true, "message": value})),
            Err(why) => refuse("400 Bad Request", why),
        }
    }
}

fn run(message: Value) -> Result<Value, String> {
    let server = SERVER.get().ok_or("Slate is still starting")?;
    if family(&message).is_empty() {
        return Err("an action is needed".to_owned());
    }
    let mut held = Held::default();
    let done = server.actions.run(&message, &mut held);
    held.release();
    server
        .window
        .record(message["act"].as_str().unwrap_or_default(), &done);
    done
}

struct Timed {
    socket: TcpStream,
    until: Instant,
}

impl Read for Timed {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.socket.set_read_timeout(Some(left))?;
        self.socket.read(buffer)
    }
}

impl Write for Timed {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.socket.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

struct Shared {
    hub: Arc<Hub>,
    config: Arc<Config>,
    store: Arc<Store>,
}

impl Shared {
    fn handle(&self, stream: &mut (impl Read + Write), host: Option<String>, gate: &Mutex<Gate>) {
        let Ok(request) = http::read(stream) else {
            return;
        };
        let account = self.config.account(SERVICE.id);
        let (status, reply) = match account.as_ref().map(|account| (account, token(account))) {
            Some((account, Ok(token))) => Door {
                hub: &self.hub,
                store: &self.store,
                token: &token,
                allowed: account.lines("actions"),
                host,
                run: &run,
            }
            .answer(&request, gate),
            Some((_, Err(why))) => refuse("503 Service Unavailable", why),
            None => refuse("503 Service Unavailable", "Webhooks are off"),
        };
        let _ = http::respond(
            stream,
            status,
            "application/json",
            "",
            reply.to_string().as_bytes(),
        );
        let _ = stream.flush();
    }
}

struct Listening {
    stop: Arc<AtomicBool>,
    port: u16,
    thread: JoinHandle<()>,
}

impl Listening {
    fn start(shared: Arc<Shared>, port: u16, tls: Option<Arc<ServerConfig>>) -> io::Result<Self> {
        let address = if tls.is_some() {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        let listener = TcpListener::bind((address, port))?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = thread::spawn(move || {
            let gate = Arc::new(Mutex::new(Gate::new()));
            let open = Arc::new(AtomicUsize::new(0));
            for socket in listener.incoming() {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(socket) = socket else { continue };
                if !socket.peer_addr().is_ok_and(|peer| is_local(peer.ip()))
                    || open.load(Ordering::Relaxed) >= OPEN
                {
                    continue;
                }
                open.fetch_add(1, Ordering::Relaxed);
                let (shared, gate, open, tls) =
                    (shared.clone(), gate.clone(), open.clone(), tls.clone());
                thread::spawn(move || {
                    if socket.set_write_timeout(Some(PATIENCE)).is_ok() {
                        let mut timed = Timed {
                            socket,
                            until: Instant::now() + PATIENCE,
                        };
                        match tls {
                            None => {
                                shared.handle(&mut timed, Some(format!("127.0.0.1:{port}")), &gate)
                            }
                            Some(tls) => {
                                if let Ok(connection) = ServerConnection::new(tls) {
                                    let mut stream = StreamOwned::new(connection, timed);
                                    shared.handle(&mut stream, None, &gate);
                                    stream.conn.send_close_notify();
                                    let _ = stream.flush();
                                }
                            }
                        }
                    }
                    open.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        Ok(Self { stop, port, thread })
    }

    fn end(self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        let _ = self.thread.join();
    }
}

fn wanted(config: &Config) -> Option<(u16, bool)> {
    if !config.allows("webhooks") {
        return None;
    }
    let account = config.account(SERVICE.id)?;
    account
        .on("on")
        .then(|| Some((port(&account).ok()?, account.on("network"))))
        .flatten()
}

fn listen(shared: &Arc<Shared>, port: u16, network: bool) -> (Vec<Listening>, String) {
    let mut listening = Vec::new();
    let mut trouble = Vec::new();
    match Listening::start(shared.clone(), port, None) {
        Ok(one) => listening.push(one),
        Err(error) => trouble.push(format!("Port {port} could not be opened: {error}")),
    }
    if network {
        let secure = Identity::load(shared.config.folder())
            .map_err(|error| error.to_string())
            .and_then(|identity| tls_config(identity).map_err(|error| error.to_string()))
            .and_then(|tls| {
                Listening::start(shared.clone(), port + 1, Some(Arc::new(tls)))
                    .map_err(|error| error.to_string())
            });
        match secure {
            Ok(one) => listening.push(one),
            Err(why) => trouble.push(format!("Port {} could not be opened: {why}", port + 1)),
        }
    }
    (listening, trouble.join(". "))
}

pub fn serve(server: Arc<Server>) {
    let _ = SERVER.set(server);
}

pub fn register(registry: &mut Registry, store: &Arc<Store>) {
    registry.service(&SERVICE);
    let shared = Arc::new(Shared {
        hub: registry.hub.clone(),
        config: registry.config.clone(),
        store: store.clone(),
    });
    registry.always("webhooks", move |_| {
        let mut current = None;
        let mut listening = Vec::<Listening>::new();
        loop {
            let next = wanted(&shared.config);
            if next != current {
                listening.drain(..).for_each(Listening::end);
                let mut trouble = String::new();
                if let Some((port, network)) = next {
                    (listening, trouble) = listen(&shared, port, network);
                }
                if !trouble.is_empty() {
                    log::write(&trouble);
                }
                *TROUBLE.lock().unwrap() = trouble;
                current = next;
            }
            shared.config.pause("webhooks", Duration::from_secs(2));
        }
    });
}

fn address_on_the_network() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

pub fn window(server: &Server, body: &Value) -> Result<Value, String> {
    let account = server.config.account(SERVICE.id);
    let port = account.as_ref().map_or(Ok(PORT), port)?;
    match body["do"].as_str().unwrap_or_default() {
        "webhooks.show" => {
            let on = account.as_ref().is_some_and(|account| account.on("on"));
            let network = account
                .as_ref()
                .is_some_and(|account| account.on("network"));
            Ok(json!({
                "on": on,
                "network": network,
                "local": format!("http://127.0.0.1:{port}"),
                "far": address_on_the_network().map(|address| format!("https://{address}:{}", port + 1)),
                "fingerprint": hex(&server.fingerprint),
                "token": account.as_ref().filter(|_| on).map(token).transpose()?,
                "trouble": TROUBLE.lock().unwrap().clone(),
                "pushed": server.hub.last("pushed"),
            }))
        }
        "pushed.remove" => server.actions.run(
            &json!({"act": "pushed.remove", "key": body["key"]}),
            &mut Held::default(),
        ),
        "webhooks.token" => {
            renew(&account.ok_or("Switch webhooks on first")?)?;
            Ok("There is a new token. Update your scripts".into())
        }
        "webhooks.folder" => {
            let folder = server.config.folder().join("widgets");
            super::pages::example(&folder)?;
            apps::execute(&folder.to_string_lossy())?;
            Ok("Opened the widgets folder".into())
        }
        other => Err(format!("unknown request {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::web::scratch;

    fn request(head: &str, body: &str) -> Request {
        let text = format!("{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        http::read(&mut text.as_bytes()).unwrap()
    }

    #[test]
    fn only_a_holder_of_the_token_from_a_script_gets_in() {
        let folder = scratch("hooks");
        let hub = Arc::new(Hub::default());
        let store = Store::open(hub.clone(), &folder);
        let ran = Mutex::new(Vec::new());
        let run = |message: Value| {
            ran.lock().unwrap().push(message);
            Ok(Value::from("done"))
        };
        let door = Door {
            hub: &hub,
            store: &store,
            token: "sesame-sesame-sesame",
            allowed: vec!["media.*", "system"],
            host: Some("127.0.0.1:47831".to_owned()),
            run: &run,
        };
        let gate = Mutex::new(Gate::new());
        let ask = |line: &str, extra: &str, body: &str| {
            let head = format!("{line} HTTP/1.1\r\nHost: localhost:47831{extra}");
            door.answer(&request(&head, body), &gate)
        };
        let key = "\r\nAuthorization: Bearer sesame-sesame-sesame";
        assert_eq!(ask("POST /push/cpu", key, "21.5").0, "200 OK");
        assert_eq!(
            ask(
                "POST /push/name?token=sesame-sesame-sesame&value=hi+there%21",
                "",
                ""
            )
            .0,
            "200 OK"
        );
        assert_eq!(store.pushed()["name"]["value"], "hi there!");
        assert_eq!(ask("GET /push", "", "").0, "401 Unauthorized");
        assert_eq!(
            ask("GET /push", "\r\nAuthorization: Bearer sesame", "").0,
            "401 Unauthorized"
        );
        for browser in [
            "\r\nOrigin: http://evil.test",
            "\r\nSec-Fetch-Site: cross-site",
        ] {
            let extra = format!("{key}{browser}");
            assert_eq!(ask("POST /push/cpu", &extra, "1").0, "403 Forbidden");
        }
        assert_eq!(ask("OPTIONS /push/cpu", key, "").0, "403 Forbidden");
        assert_eq!(ask("POST /refresh", key, "").0, "200 OK");
        assert_eq!(ask("POST /refresh", "", "").0, "401 Unauthorized");
        assert_eq!(
            ask(
                "POST /act",
                key,
                "{\"act\":\"media.toggle\",\"ask\":1,\"tell\":true}"
            )
            .0,
            "200 OK"
        );
        for refused in ["end", "system.shutdown", "mediax.toggle"] {
            let body = json!({"act": refused}).to_string();
            assert_eq!(ask("POST /act", key, &body).0, "403 Forbidden", "{refused}");
        }
        assert_eq!(
            ran.lock().unwrap().as_slice(),
            [json!({"act": "media.toggle"})]
        );
        assert_eq!(
            ask("POST /page", key, "{\"page\":2}").1["error"],
            "No tablet is connected"
        );
        let big = "x".repeat(BODY + 1);
        assert_eq!(ask("POST /notify", key, &big).0, "413 Content Too Large");
        let other = door.answer(
            &request("GET /push HTTP/1.1\r\nHost: rebound.test:47831", ""),
            &Mutex::new(Gate::new()),
        );
        assert_eq!(other.0, "403 Forbidden");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn floods_and_guessing_are_stopped_for_a_while() {
        let start = Instant::now();
        let mut gate = Gate::new();
        gate.refilled = start;
        assert!((0..30).all(|_| gate.pass(start)));
        assert!(!gate.pass(start));
        assert!(gate.pass(start + Duration::from_secs(1)));
        gate.wrong.extend([start; WRONG]);
        assert!(!gate.pass(start + Duration::from_secs(30)));
        assert!(gate.pass(start + Duration::from_secs(61)));
    }

    #[test]
    fn nothing_listens_while_webhooks_are_off() {
        let folder = std::env::temp_dir().join(format!("slate-hooks-off-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        config
            .update(|settings| {
                settings.services.insert(
                    SERVICE.id.to_owned(),
                    vec![crate::services::Entry {
                        id: "off-test".to_owned(),
                        values: [("on".to_owned(), "yes".to_owned())].into(),
                    }],
                );
            })
            .unwrap();
        assert!(wanted(&config).is_some());
        config
            .update(|settings| settings.switch("webhooks", false))
            .unwrap();
        assert!(wanted(&config).is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
