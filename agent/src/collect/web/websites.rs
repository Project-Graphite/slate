use super::address::{self, Address};
use super::{fetch, store::Store, time};
use crate::apps;
use crate::config::Config;
use crate::hub::Hub;
use crate::log;
use crate::overlay::{self, Tone};
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use crate::tls::{self, Secure, Trust};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HOPS: usize = 3;
const HEAD: usize = 32 * 1024;
const BODY: usize = 64 * 1024;
const HISTORY: usize = 30;
const AGAIN: Duration = Duration::from_secs(10);

pub static SERVICE: Service = Service {
    id: "website",
    name: "Websites",
    about: "Asks your sites whether they answer. Only the site itself is contacted",
    group: "Web",
    help: "A site is checked while a widget shows it. Switch on the alert to check it always and be told when it goes down",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "the name",
            ask: Ask::Text("My site"),
            needed: false,
        },
        Field {
            key: "address",
            title: "the address",
            ask: Ask::Text("https://example.com"),
            needed: true,
        },
        Field {
            key: "status",
            title: "Expected status",
            ask: Ask::Text("Any success"),
            needed: false,
        },
        Field {
            key: "text",
            title: "Words the page must have",
            ask: Ask::Text("Optional"),
            needed: false,
        },
        Field {
            key: "every",
            title: "Check every",
            ask: Ask::Pick(spans),
            needed: false,
        },
        Field {
            key: "alerts",
            title: "Tell me when it goes down",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "own",
            title: "Accept the site's own certificate and remember it",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &["websites"],
    check,
};

fn spans() -> Vec<(String, String)> {
    [
        ("60", "Minute"),
        ("300", "5 minutes"),
        ("900", "15 minutes"),
        ("3600", "Hour"),
    ]
    .map(|(value, name)| (value.to_owned(), name.to_owned()))
    .into()
}

#[derive(Debug, Default, PartialEq)]
struct Probe {
    code: Option<u16>,
    ms: u64,
    why: Option<String>,
    expires: Option<u64>,
    print: Option<String>,
}

struct Want<'a> {
    address: &'a str,
    status: Option<u16>,
    text: String,
    own: bool,
    print: &'a str,
}

impl<'a> Want<'a> {
    fn of(account: &'a Account) -> Result<Self, String> {
        let status = match account.text("status") {
            "" => None,
            written => Some(
                written
                    .parse()
                    .ok()
                    .filter(|code| (100..600).contains(code))
                    .ok_or("The expected status is a number such as 200")?,
            ),
        };
        let address = account.text("address");
        let to =
            address::split(address).ok_or("The address must start with http:// or https://")?;
        let print = account
            .text("fingerprint")
            .split_once(' ')
            .filter(|(known, _)| *known == to.authority)
            .map_or("", |(_, print)| print);
        Ok(Self {
            address,
            status,
            text: account.text("text").to_lowercase(),
            own: account.on("own"),
            print,
        })
    }
}

fn der(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = bytes.split_first()?;
    let (&first, mut rest) = rest.split_first()?;
    let mut length = usize::from(first);
    if first & 0x80 != 0 {
        let count = usize::from(first & 0x7f);
        if count > 3 {
            return None;
        }
        length = rest
            .get(..count)?
            .iter()
            .fold(0, |length, byte| length << 8 | usize::from(*byte));
        rest = &rest[count..];
    }
    Some((tag, rest.get(..length)?, rest.get(length..)?))
}

fn expiry(certificate: &[u8]) -> Option<u64> {
    let (_, certificate, _) = der(certificate)?;
    let (_, signed, _) = der(certificate)?;
    let (tag, _, mut rest) = der(signed)?;
    if tag == 0xa0 {
        rest = der(rest)?.2;
    }
    let (_, _, rest) = der(rest)?;
    let (_, _, rest) = der(rest)?;
    let (_, validity, _) = der(rest)?;
    let (_, _, until) = der(validity)?;
    let (tag, until, _) = der(until)?;
    let until = std::str::from_utf8(until).ok()?;
    let until = match tag {
        0x17 => {
            let century = if until.get(..2)? < "50" { "20" } else { "19" };
            format!("{century}{until}")
        }
        _ => until.to_owned(),
    };
    let part = |from: usize, to: usize| until.get(from..to);
    time::read(&format!(
        "{}-{}-{}T{}:{}:{}Z",
        part(0, 4)?,
        part(4, 6)?,
        part(6, 8)?,
        part(8, 10)?,
        part(10, 12)?,
        part(12, 14)?
    ))
}

enum Line {
    Plain(TcpStream),
    Secure(Box<Secure>),
}

impl Line {
    fn stream(&mut self) -> &mut dyn ReadWrite {
        match self {
            Self::Plain(stream) => stream,
            Self::Secure(stream) => stream.as_mut(),
        }
    }
}

trait ReadWrite: Read + Write {}

impl<T: Read + Write> ReadWrite for T {}

fn refused(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::ConnectionRefused => "The connection was refused",
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "It did not answer in time",
        _ => "The connection broke off",
    }
    .to_owned()
}

fn connect(to: &Address, want: &Want, probe: &mut Probe) -> Result<Line, String> {
    if (to.host, to.port).to_socket_addrs().is_err() {
        return Err("The name could not be found".to_owned());
    }
    let dial = || tls::dial(to.host, to.port, fetch::PATIENCE).map_err(|error| refused(&error));
    if !to.secure {
        return dial().map(Line::Plain);
    }
    let trust = if want.own {
        Trust::Pinned(want.print.to_owned())
    } else {
        Trust::Windows
    };
    match tls::secure(dial()?, to.host, trust) {
        Ok((stream, print)) => {
            probe.expires = stream
                .conn
                .peer_certificates()
                .and_then(|chain| expiry(chain.first()?));
            if want.own {
                probe.print = Some(format!("{} {print}", to.authority));
            }
            Ok(Line::Secure(Box::new(stream)))
        }
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            probe.expires = tls::secure(dial()?, to.host, Trust::Pinned(String::new()))
                .ok()
                .and_then(|(stream, _)| expiry(stream.conn.peer_certificates()?.first()?));
            Err(if probe.expires.is_some_and(|at| at < now_ms()) {
                "The certificate has expired".to_owned()
            } else if want.own && !want.print.is_empty() {
                "The certificate is not the remembered one. Switch remembering off and on again if you changed it"
                    .to_owned()
            } else {
                "The certificate is not trusted".to_owned()
            })
        }
        Err(error) => Err(refused(&error)),
    }
}

fn dechunk(mut bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    while let Some(end) = bytes.windows(2).position(|pair| pair == b"\r\n") {
        let size = std::str::from_utf8(&bytes[..end])
            .ok()
            .and_then(|line| usize::from_str_radix(line.split(';').next()?.trim(), 16).ok())
            .unwrap_or_default();
        let rest = &bytes[end + 2..];
        if size == 0 {
            break;
        }
        body.extend_from_slice(&rest[..size.min(rest.len())]);
        bytes = rest.get(size.saturating_add(2)..).unwrap_or_default();
    }
    body
}

struct Answer {
    status: u16,
    location: String,
    kind: String,
    body: Vec<u8>,
}

fn exchange(line: &mut Line, to: &Address, read_body: bool) -> Result<Answer, String> {
    let path = if to.path.starts_with('/') {
        to.path.to_owned()
    } else {
        format!("/{}", to.path)
    };
    let stream = line.stream();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {}\r\nUser-Agent: Slate\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
        to.authority
    )
    .and_then(|()| stream.flush())
    .map_err(|error| refused(&error))?;
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    let end = loop {
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break end;
        }
        let length = stream.read(&mut chunk).map_err(|error| refused(&error))?;
        if length == 0 || bytes.len() > HEAD {
            return Err("It did not answer like a website".to_owned());
        }
        bytes.extend_from_slice(&chunk[..length]);
    };
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|first| first.strip_prefix("HTTP/")?.split(' ').nth(1)?.parse().ok())
        .ok_or("It did not answer like a website")?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.trim()))
        .collect::<HashMap<_, _>>();
    let header = |name: &str| headers.get(name).copied().unwrap_or_default().to_owned();
    let mut body = bytes.split_off(end + 4);
    if read_body {
        let length = header("content-length").parse::<usize>().ok();
        while body.len() < BODY && length.is_none_or(|length| body.len() < length) {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(length) => body.extend_from_slice(&chunk[..length]),
            }
        }
        if header("transfer-encoding").contains("chunked") {
            body = dechunk(&body);
        }
    }
    Ok(Answer {
        status,
        location: header("location"),
        kind: header("content-type"),
        body,
    })
}

fn follow(want: &Want, probe: &mut Probe) -> Result<(), String> {
    let mut url = want.address.to_owned();
    for hop in 0..=HOPS {
        let to = address::split(&url).ok_or("It moved to an address Slate cannot open")?;
        let pin = Want {
            address: want.address,
            status: want.status,
            text: String::new(),
            own: want.own,
            print: if hop == 0 { want.print } else { "" },
        };
        let kept = probe.print.take();
        let mut line = connect(&to, &pin, probe)?;
        probe.print = kept.or_else(|| probe.print.take());
        let answer = exchange(&mut line, &to, !want.text.is_empty())?;
        let status = answer.status;
        probe.code = Some(status);
        if matches!(status, 301 | 302 | 303 | 307 | 308) && want.status != Some(status) {
            url = address::join(&url, &answer.location)
                .ok_or("It moved to an address Slate cannot open")?;
            continue;
        }
        let fine = want
            .status
            .map_or((200..400).contains(&status), |wanted| wanted == status);
        if !fine {
            return Err(format!("It answered with {status}"));
        }
        let charset = answer
            .kind
            .split_once("charset=")
            .map_or("", |(_, set)| set);
        if !want.text.is_empty()
            && !fetch::decode(&answer.body, charset)
                .to_lowercase()
                .contains(&want.text)
        {
            return Err("The words are not on the page".to_owned());
        }
        return Ok(());
    }
    Err("It moves too many times".to_owned())
}

fn probe(want: &Want) -> Probe {
    let started = Instant::now();
    let mut probe = Probe::default();
    probe.why = follow(want, &mut probe).err();
    probe.ms = started.elapsed().as_millis() as u64;
    probe
}

fn title(account: &Account) -> String {
    match account.text("name") {
        "" => address::split(account.text("address"))
            .map_or("Website", |to| to.host)
            .to_owned(),
        name => name.to_owned(),
    }
}

fn check(account: &Account) -> Result<String, String> {
    let found = probe(&Want::of(account)?);
    match found.why {
        Some(why) => Err(why),
        None => Ok(format!("{} answered in {} ms", title(account), found.ms)),
    }
}

struct Site {
    watched: String,
    up: Option<bool>,
    failed: bool,
    last: Probe,
    since: u64,
    checked: u64,
    history: Vec<Option<u64>>,
    due: Instant,
}

impl Site {
    fn new(watched: String) -> Self {
        Self {
            watched,
            up: None,
            failed: false,
            last: Probe::default(),
            since: 0,
            checked: 0,
            history: Vec::new(),
            due: Instant::now(),
        }
    }

    fn take(&mut self, probe: Probe, every: Duration, now: u64) -> Option<bool> {
        let up = probe.why.is_none();
        let doubted = !up && !self.failed && self.up != Some(false);
        self.failed = !up;
        self.checked = now;
        self.history.push(up.then_some(probe.ms));
        self.history
            .drain(..self.history.len().saturating_sub(HISTORY));
        self.last = probe;
        self.due = Instant::now() + if doubted { AGAIN } else { every };
        if doubted || self.up == Some(up) {
            return None;
        }
        let before = self.up.replace(up);
        self.since = now;
        (!up || before.is_some()).then_some(up)
    }
}

struct Sites {
    config: Arc<Config>,
    store: Arc<Store>,
    state: Mutex<HashMap<String, Site>>,
}

impl Sites {
    fn state(&self) -> Value {
        let accounts = self.config.accounts(SERVICE.id);
        if accounts.is_empty() {
            return json!({"setup": false});
        }
        let state = self.state.lock().unwrap();
        let sites = accounts
            .iter()
            .map(|account| {
                let site = state.get(&account.id);
                json!({
                    "id": account.id,
                    "name": title(account),
                    "up": site.and_then(|site| site.up),
                    "code": site.and_then(|site| site.last.code),
                    "ms": site.map(|site| site.last.ms),
                    "why": site.and_then(|site| site.last.why.as_ref()),
                    "expires": site.and_then(|site| site.last.expires),
                    "since": site.map(|site| site.since),
                    "checked": site.map(|site| site.checked),
                    "history": site.map(|site| site.history.as_slice()),
                    "alerts": account.on("alerts"),
                })
            })
            .collect::<Vec<_>>();
        json!({"setup": true, "sites": sites})
    }

    fn step(&self, hub: &Hub, watched: bool) {
        for account in self.config.accounts(SERVICE.id) {
            let alerts = account.on("alerts");
            if !(watched || alerts) {
                continue;
            }
            let settings = ["address", "status", "text", "own", "every"]
                .map(|key| account.text(key))
                .join("\n");
            {
                let mut state = self.state.lock().unwrap();
                let site = state
                    .entry(account.id.clone())
                    .or_insert_with(|| Site::new(settings.clone()));
                if site.watched != settings {
                    *site = Site::new(settings.clone());
                }
                if Instant::now() < site.due {
                    continue;
                }
            }
            let every = Duration::from_secs(account.text("every").parse().unwrap_or(60).max(30));
            let mut found = match Want::of(&account) {
                Ok(want) => probe(&want),
                Err(why) => Probe {
                    why: Some(why),
                    ..Probe::default()
                },
            };
            if let Some(print) = found.print.take()
                && print != account.text("fingerprint")
                && found.why.is_none()
                && let Err(why) = self.config.remember(&account, "fingerprint", &print)
            {
                log::write(&why);
            }
            let why = found.why.clone().unwrap_or_default();
            let now = now_ms();
            let changed = self
                .state
                .lock()
                .unwrap()
                .get_mut(&account.id)
                .and_then(|site| site.take(found, every, now));
            if let Some(up) = changed
                && alerts
            {
                self.tell(hub, &account, up, &why);
            }
            hub.publish("websites", &self.state());
        }
    }

    fn tell(&self, hub: &Hub, account: &Account, up: bool, why: &str) {
        let name = title(account);
        let said = if up {
            format!("{name} is back")
        } else {
            format!("{name} is down")
        };
        if !up {
            hub.publish(
                "websitedown",
                &json!({"id": account.id, "name": name, "why": why, "at": now_ms()}),
            );
        }
        if !self.config.read(|settings| settings.quiet) {
            overlay::tell(if up { Tone::Done } else { Tone::Problem }, &said);
        }
        let message = json!({"title": said, "text": why, "level": if up { "ok" } else { "error" }, "sound": !up});
        if let Err(why) = self.store.notify(&message) {
            log::write(&why);
        }
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        match message["act"].as_str().unwrap_or_default() {
            "websites.check" => {
                for site in self.state.lock().unwrap().values_mut() {
                    site.due = Instant::now();
                }
                Ok("Checking the sites".into())
            }
            "websites.open" => {
                let account = self
                    .config
                    .accounts(SERVICE.id)
                    .into_iter()
                    .find(|account| message["id"] == account.id.as_str())
                    .ok_or("That site is no longer set up")?;
                apps::open_link(account.text("address")).map(Value::from)
            }
            other => Err(format!("unknown action {other}")),
        }
    }
}

pub fn register(registry: &mut Registry, store: &Arc<Store>) {
    registry.service(&SERVICE);
    registry.hub.know("websites");
    registry.hub.know("websitedown");
    let sites = Arc::new(Sites {
        config: registry.config.clone(),
        store: store.clone(),
        state: Mutex::default(),
    });
    let acting = sites.clone();
    registry.family("websites", &[], move |message| acting.act(message));
    registry.always("websites", move |hub| {
        loop {
            let watched = hub.watched("websites");
            if sites.config.allows("websites") {
                sites.step(&hub, watched);
            }
            if watched {
                hub.publish("websites", &sites.state());
            }
            sites.config.pause("websites", Duration::from_secs(1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::fetch::tests::{reply, serve};
    use super::*;
    use crate::identity::Identity;

    fn want<'a>(address: &'a str, status: Option<u16>, text: &str) -> Want<'a> {
        Want {
            address,
            status,
            text: text.to_owned(),
            own: false,
            print: "",
        }
    }

    #[test]
    fn a_site_is_up_only_with_the_expected_status_and_words() {
        let server = serve(vec![
            reply("302 Found", "Location: /home\r\n", ""),
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n3\r\nWel\r\n2\r\nco\r\n2\r\nme\r\n0\r\n\r\n".to_owned(),
            reply("200 OK", "", "Welcome"),
            reply("401 Unauthorized", "", ""),
            reply("503 Busy", "", ""),
        ]);
        assert_eq!(probe(&want(&server, None, "welcome")).why, None);
        assert_eq!(
            probe(&want(&server, None, "goodbye")).why.unwrap(),
            "The words are not on the page"
        );
        assert_eq!(probe(&want(&server, Some(401), "")).why, None);
        let down = probe(&want(&server, None, ""));
        assert_eq!(
            (down.code, down.why.unwrap().as_str()),
            (Some(503), "It answered with 503")
        );
    }

    #[test]
    fn the_end_of_a_certificate_is_read() {
        let folder = crate::collect::web::scratch("websites");
        let identity = Identity::load(&folder).unwrap();
        let until = expiry(&identity.certificate).unwrap();
        assert_eq!(time::date(until), "2076-01-01");
        assert_eq!(expiry(b"\x30\x84\xff"), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn down_is_said_after_a_second_failure_and_once() {
        let mut site = Site::new(String::new());
        let hour = Duration::from_secs(3_600);
        let good = || Probe::default();
        let bad = || Probe {
            why: Some("no".to_owned()),
            ..Probe::default()
        };
        assert_eq!(site.take(good(), hour, 1), None);
        assert_eq!(site.take(bad(), hour, 2), None);
        assert_eq!(site.up, Some(true));
        assert_eq!(site.take(bad(), hour, 3), Some(false));
        assert_eq!(site.take(bad(), hour, 4), None);
        assert_eq!(site.take(good(), hour, 5), Some(true));
        assert_eq!(site.history.len(), 5);
    }
}
