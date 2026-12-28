use crate::actions::{Actions, family, permit, superseded};
use crate::board::Boards;
use crate::collect::bridge::{updates, usb};
use crate::config::{Access, Config, Device};
use crate::hub::{self, Hub};
use crate::identity::{Identity, pairing_code, sha256, tls_config};
use crate::input::{self, Held};
use crate::overlay::{self, Tone};
use crate::registry::{Apart, Pipe};
use crate::tray;
use crate::window::{self, Window};
use ring::rand::{SecureRandom, SystemRandom};
use rustls::{ServerConfig, ServerConnection};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::io::AsRawSocket;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Networking::WinSock::{
    IPPROTO_TCP, SO_KEEPALIVE, SOCKET, SOL_SOCKET, TCP_KEEPIDLE, TCP_MAXRT, setsockopt,
};

pub const PORT: u16 = 47830;
pub const VERSION: u64 = 2;
const STRANGERS: usize = 8;
const GREETING: Duration = Duration::from_secs(10);
const LEFT: Duration = Duration::from_millis(300);
const SILENCE: Duration = Duration::from_secs(50);
const HELD_PATIENCE: Duration = Duration::from_secs(3);
const STREAM_LOST_SECONDS: u32 = 5;
const STREAM_QUIET_SECONDS: u32 = 20;
const LINE_LIMIT: usize = 128 * 1024;
const PAIRED_LINE_LIMIT: usize = 24 * 1024 * 1024;

pub struct Server {
    pub hub: Arc<Hub>,
    pub config: Arc<Config>,
    pub actions: Arc<Actions>,
    pub window: Window,
    pub boards: Boards,
    pub fingerprint: [u8; 32],
    tls: Arc<ServerConfig>,
    strangers: AtomicUsize,
    pairing_until: Mutex<Option<Instant>>,
    asking: Mutex<()>,
}

impl Server {
    pub fn new(
        hub: Arc<Hub>,
        config: Arc<Config>,
        actions: Arc<Actions>,
        identity: Identity,
    ) -> Result<Self, rustls::Error> {
        Ok(Self {
            window: Window::default(),
            boards: Boards::new(config.folder()),
            hub,
            config,
            actions,
            fingerprint: identity.fingerprint,
            tls: Arc::new(tls_config(identity)?),
            strangers: AtomicUsize::new(0),
            pairing_until: Mutex::new(None),
            asking: Mutex::new(()),
        })
    }

    pub fn open_pairing(&self) {
        *self.pairing_until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(180));
    }

    pub fn pairing_open(&self) -> bool {
        self.config.read(|settings| settings.devices.is_empty()) || self.pairing_left() > 0
    }

    pub fn pairing_left(&self) -> u64 {
        self.pairing_until.lock().unwrap().map_or(0, |until| {
            until.saturating_duration_since(Instant::now()).as_secs()
        })
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        let name = tidy(name);
        self.config
            .update(|settings| {
                for device in &mut settings.devices {
                    if device.id == id {
                        device.name.clone_from(&name);
                    }
                }
            })
            .map_err(|error| format!("The name was not saved: {error}"))?;
        self.hub.rename(id, &name);
        self.window.tablets_changed();
        tray::refresh();
        Ok(())
    }

    pub fn rest_devices(&self) -> Result<String, String> {
        if let Some(why) = self.actions.mods.refuses("devices.rest") {
            return Err(why);
        }
        if self.hub.devices().is_empty() {
            return Err("No device is connected".to_owned());
        }
        self.hub
            .broadcast(format!("{}\n", json!({"t": "rest"})).into());
        Ok("Asked connected devices to dim their screens".to_owned())
    }

    pub fn forget(&self, id: &str) -> Result<(), String> {
        self.config
            .update(|settings| settings.devices.retain(|known| known.id != id))
            .map_err(|error| format!("The device was not forgotten: {error}"))?;
        self.hub.drop_device(id);
        self.window.tablets_changed();
        tray::refresh();
        Ok(())
    }

    pub fn listen(self: Arc<Self>, listener: TcpListener) {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { continue };
            if !socket.peer_addr().is_ok_and(|peer| is_local(peer.ip())) {
                continue;
            }
            if self.strangers.fetch_add(1, Ordering::Relaxed) >= STRANGERS {
                self.strangers.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            let server = self.clone();
            thread::spawn(move || {
                let greeted = server.greet(socket);
                server.strangers.fetch_sub(1, Ordering::Relaxed);
                if let Ok(Some((mut line, device, hello))) = greeted {
                    if hello["t"] == "stream" {
                        server.stream(line, device, &hello);
                    } else {
                        server.serve(&mut line, device, hello["app"].as_u64());
                    }
                }
            });
        }
    }

    fn greet(&self, socket: TcpStream) -> io::Result<Option<(Line, Device, Value)>> {
        socket.set_nodelay(true)?;
        socket.set_write_timeout(Some(GREETING))?;
        let mut line = Line::new(socket, self.tls.clone())?;
        let hello = line.read(GREETING, LINE_LIMIT)?;
        match hello["t"].as_str() {
            _ if hello["v"] != VERSION => {
                line.write(&json!({"t": "denied", "why": "version"}))?;
                Ok(None)
            }
            Some("hello" | "stream") => {
                let hash = hex(&sha256(
                    hello["token"].as_str().unwrap_or_default().as_bytes(),
                ));
                let device = self.config.read(|settings| {
                    settings
                        .devices
                        .iter()
                        .find(|device| device.id == hello["device"] && device.token_hash == hash)
                        .cloned()
                });
                match device {
                    Some(device) => {
                        if hello["t"] == "stream" {
                            notice_a_lost_device(&line.writer.socket)?;
                        }
                        Ok(Some((line, device, hello)))
                    }
                    None => {
                        line.write(&json!({"t": "denied", "why": "unpaired"}))?;
                        Ok(None)
                    }
                }
            }
            Some("pair") => Ok(self
                .pair(line, &hello)?
                .map(|(line, device)| (line, device, Value::Null))),
            _ => Ok(None),
        }
    }

    fn pair(&self, mut line: Line, request: &Value) -> io::Result<Option<(Line, Device)>> {
        let (Some(id), Some(commit)) = (
            request["device"].as_str().filter(|id| {
                (16..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
            }),
            request["commit"].as_str(),
        ) else {
            return Ok(None);
        };
        if !self.pairing_open() {
            line.write(&json!({"t": "denied", "why": "closed"}))?;
            return Ok(None);
        }
        let Ok(_asking) = self.asking.try_lock() else {
            line.write(&json!({"t": "denied", "why": "busy"}))?;
            return Ok(None);
        };
        let nonce = random::<16>()?;
        line.write(&json!({"t": "nonce", "nonce": hex(&nonce)}))?;
        let reveal = line.read(GREETING, LINE_LIMIT)?;
        let revealed = reveal["nonce"].as_str().and_then(unhex).unwrap_or_default();
        if revealed.len() != 16 || hex(&sha256(&revealed)) != commit {
            return Ok(None);
        }
        let name = tidy(request["name"].as_str().unwrap_or_default());
        let code = pairing_code(&self.fingerprint, &revealed, &nonce);
        self.window.asking(Some((name.clone(), code.clone())));
        let answered = AtomicBool::new(false);
        let accepted = thread::scope(|scope| {
            scope.spawn(|| {
                while !answered.load(Ordering::Relaxed) {
                    if line.writer.left() {
                        let _ = tray::answer_pairing(false);
                        thread::sleep(LEFT);
                    }
                }
            });
            let accepted = tray::confirm_pairing(&name, &code);
            answered.store(true, Ordering::Relaxed);
            accepted
        });
        self.window.asking(None);
        if !accepted {
            line.write(&json!({"t": "denied", "why": "declined"}))?;
            return Ok(None);
        }
        let token = hex(&random::<32>()?);
        let device = Device {
            id: id.to_owned(),
            name,
            token_hash: hex(&sha256(token.as_bytes())),
            access: self.access(id),
        };
        line.write(&json!({"t": "paired", "token": token}))?;
        self.config.update(|settings| {
            settings.devices.retain(|known| known.id != device.id);
            settings.devices.push(device.clone());
        })?;
        *self.pairing_until.lock().unwrap() = None;
        Ok(Some((line, device)))
    }

    fn access(&self, id: &str) -> Access {
        self.config.read(|settings| {
            settings
                .devices
                .iter()
                .find(|device| device.id == id)
                .map(|device| device.access)
                .unwrap_or_default()
        })
    }

    pub fn allow(&self, id: &str, access: Access) -> Result<(), String> {
        self.config
            .update(|settings| {
                for device in &mut settings.devices {
                    if device.id == id {
                        device.access = access;
                    }
                }
            })
            .map_err(|error| format!("Could not save permissions: {error}"))?;
        self.hub.drop_device(id);
        Ok(())
    }

    fn keep_questions_back(&self, id: &str) {
        if self.access(id) != Access::Everything {
            self.hub.withhold(id, "asking", &json!({"asking": []}));
        }
    }

    fn knows(&self, device: &Device) -> bool {
        self.config.read(|settings| {
            settings
                .devices
                .iter()
                .any(|known| known.id == device.id && known.token_hash == device.token_hash)
        })
    }

    fn stream(&self, line: Line, device: Device, hello: &Value) {
        let writer = line.writer.clone();
        let of = hello["of"].as_str().unwrap_or_default();
        if let Some(run) = self.actions.streams.get(of) {
            let allowed = permit(self.access(&device.id), &json!({"act": of}))
                .and_then(|()| self.actions.mods.refuses(of).map_or(Ok(()), Err));
            let mut pipe = Raw {
                server: self,
                line,
                device,
                of,
            };
            match allowed {
                Err(why) => {
                    let _ = pipe.send(format!("{}\n", json!({"ok": false, "say": why})).as_bytes());
                }
                Ok(()) => run(hello, &mut pipe),
            }
        }
        writer.close();
    }

    fn serve(self: &Arc<Self>, line: &mut Line, device: Device, app: Option<u64>) {
        let (out, lines) = channel();
        let writer = line.writer.clone();
        let client = self
            .hub
            .join(device.id.clone(), device.name.clone(), out.clone());
        let by = if writer
            .socket
            .peer_addr()
            .is_ok_and(|peer| peer.ip().is_loopback())
        {
            usb::by()
        } else {
            usb::check_again();
            "wifi"
        };
        self.hub.came(client, by, app);
        tray::refresh();
        let _ = out.send(
            format!(
                "{}\n",
                json!({"t": "welcome", "pc": computer_name(), "v": VERSION, "now": now_ms(), "by": by, "newer": app.and_then(updates::newer_app)})
            )
            .into(),
        );
        let _ = out.send(self.boards.hello());
        if self.window.sharing() {
            let _ = out.send(window::SHARE.into());
        }
        self.window.tablets_changed();
        thread::spawn(move || {
            writer.pump(lines);
            writer.close();
        });
        let mut lanes = HashMap::<String, Sender<Value>>::new();
        while let Ok(mut message) = line.read(SILENCE, PAIRED_LINE_LIMIT) {
            if !self.knows(&device) {
                break;
            }
            match message["t"].as_str() {
                Some("watch") => {
                    if self.access(&device.id) != Access::Everything
                        && let Some(topics) = message["topics"].as_object_mut()
                    {
                        topics.remove("asking");
                    }
                    self.hub.watch(client, &message["topics"]);
                    self.keep_questions_back(&device.id);
                }
                Some("ping") => {
                    let _ = out.send("{\"t\":\"pong\"}\n".into());
                }
                Some("do") => {
                    if let Err(error) = permit(self.access(&device.id), &message) {
                        if !message["ask"].is_null() {
                            let reply = json!({"t": "done", "ok": false, "error": error, "ask": message["ask"]});
                            let _ = out.send(format!("{reply}\n").into());
                        }
                        continue;
                    }
                    message["client"] = client.into();
                    let lane = lanes
                        .entry(lane_of(&message))
                        .or_insert_with(|| self.lane(out.clone()));
                    let _ = lane.send(message);
                }
                Some("picture") => self.window.received(&device.id, message),
                Some("desk") if !self.window.sharing() => {}
                Some(
                    "desk" | "catalogue" | "board.join" | "board.put" | "file.want" | "file.put",
                ) => {
                    self.boards.received(self, &device, message, &out);
                }
                _ => {}
            }
        }
        if let Some(talk) = lanes.get("talk") {
            let _ = talk.send(json!({"act": "talk.gone", "client": client}));
        }
        self.hub.leave(client);
        self.window.left();
        tray::refresh();
    }

    fn lane(self: &Arc<Self>, out: Sender<Arc<str>>) -> Sender<Value> {
        let (lane, messages) = channel::<Value>();
        let server = self.clone();
        thread::spawn(move || {
            let mut waiting = VecDeque::new();
            let mut held = Held::default();
            let mut failed = String::new();
            loop {
                if waiting.is_empty() {
                    let next = if held.is_empty() {
                        messages.recv().map_err(|_| RecvTimeoutError::Disconnected)
                    } else {
                        messages.recv_timeout(HELD_PATIENCE)
                    };
                    match next {
                        Ok(message) => waiting.push_back(message),
                        Err(RecvTimeoutError::Timeout) => held.release(),
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                waiting.extend(messages.try_iter());
                let Some(mut message) = waiting.pop_front() else {
                    continue;
                };
                input::gather(&mut message, &mut waiting);
                let done = if superseded(&message, &waiting) {
                    Ok(Value::Null)
                } else {
                    server.actions.run(&message, &mut held)
                };
                if let Err(error) = &done
                    && *error != failed
                {
                    crate::log::write(&format!("{} failed: {error}", message["act"]));
                    failed.clone_from(error);
                }
                if message["ask"].is_null() {
                    continue;
                }
                if message["pressed"] == true {
                    server
                        .window
                        .record(message["act"].as_str().unwrap_or_default(), &done);
                }
                if message["tell"] == true
                    && !server.config.read(|settings| settings.quiet)
                    && let Some(text) = done
                        .as_ref()
                        .map_or_else(|error| Some(error.as_str()), Value::as_str)
                {
                    overlay::tell(
                        if done.is_ok() {
                            Tone::Done
                        } else {
                            Tone::Problem
                        },
                        text,
                    );
                }
                let mut reply = match done {
                    Ok(value) => json!({"t": "done", "ok": true, "v": value}),
                    Err(error) => json!({"t": "done", "ok": false, "error": error}),
                };
                reply["ask"] = message["ask"].clone();
                let _ = out.send(format!("{reply}\n").into());
            }
            held.release();
        });
        lane
    }
}

fn lane_of(message: &Value) -> String {
    let action = message["act"].as_str().unwrap_or_default();
    if action == "icon"
        || [".art", ".cover", ".frame", ".picture"]
            .iter()
            .any(|kind| action.ends_with(kind))
    {
        format!(
            "{action} {}",
            message["ask"].as_u64().unwrap_or_default() % 4
        )
    } else {
        family(message).to_owned()
    }
}

struct Raw<'a> {
    server: &'a Server,
    line: Line,
    device: Device,
    of: &'a str,
}

impl Pipe for Raw<'_> {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.line.writer.send(bytes)
    }

    fn take(&mut self, patience: Duration) -> io::Result<Vec<u8>> {
        if self.line.pending.is_empty()
            && let Err(error) = self.line.receive(patience)
            && !matches!(
                error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            )
        {
            return Err(error);
        }
        Ok(std::mem::take(&mut self.line.pending))
    }

    fn alive(&self) -> bool {
        self.server.knows(&self.device)
            && permit(
                self.server.access(&self.device.id),
                &json!({"act": self.of}),
            )
            .is_ok()
    }

    fn apart(&self) -> Apart {
        let writer = self.line.writer.clone();
        Box::new(move |bytes| writer.send(bytes))
    }
}

struct Writer {
    socket: TcpStream,
    tls: Mutex<ServerConnection>,
}

impl Writer {
    fn send(&self, bytes: &[u8]) -> io::Result<()> {
        let mut tls = self.tls.lock().unwrap();
        tls.writer().write_all(bytes)?;
        self.flush(&mut tls)
    }

    fn flush(&self, tls: &mut ServerConnection) -> io::Result<()> {
        while tls.wants_write() {
            tls.write_tls(&mut &self.socket)?;
        }
        Ok(())
    }

    fn pump(&self, lines: Receiver<Arc<str>>) {
        let mut waiting = Vec::new();
        let mut batch = Vec::new();
        while let Ok(line) = lines.recv() {
            waiting.push(line);
            waiting.extend(lines.try_iter());
            for line in hub::newest(&waiting) {
                batch.extend_from_slice(line.as_bytes());
            }
            if self.send(&batch).is_err() || waiting.iter().any(|line| **line == *hub::LAST) {
                return;
            }
            waiting.clear();
            batch.clear();
        }
    }

    fn left(&self) -> bool {
        let heard = self
            .socket
            .set_read_timeout(Some(LEFT))
            .and_then(|()| self.socket.peek(&mut [0]));
        !heard.is_err_and(|error| {
            matches!(
                error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            )
        })
    }

    fn close(&self) {
        let _ = self.socket.shutdown(std::net::Shutdown::Both);
    }
}

struct Line {
    writer: Arc<Writer>,
    pending: Vec<u8>,
}

impl Line {
    fn new(socket: TcpStream, config: Arc<ServerConfig>) -> io::Result<Self> {
        let mut tls = ServerConnection::new(config).map_err(io::Error::other)?;
        tls.set_buffer_limit(None);
        Ok(Self {
            writer: Arc::new(Writer {
                socket,
                tls: Mutex::new(tls),
            }),
            pending: Vec::new(),
        })
    }

    fn write(&self, message: &Value) -> io::Result<()> {
        self.writer.send(format!("{message}\n").as_bytes())
    }

    fn read(&mut self, patience: Duration, limit: usize) -> io::Result<Value> {
        let deadline = Instant::now() + patience;
        let mut searched = 0;
        loop {
            if let Some(end) = self.pending[searched..]
                .iter()
                .position(|byte| *byte == b'\n')
            {
                let line = self.pending.drain(..=searched + end).collect::<Vec<_>>();
                return Ok(serde_json::from_slice(&line)?);
            }
            searched = self.pending.len();
            if self.pending.len() > limit {
                return Err(io::Error::other("the line is too long"));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.receive(left)?;
        }
    }

    fn receive(&mut self, patience: Duration) -> io::Result<()> {
        let mut raw = [0; 16 * 1024];
        let mut socket = &self.writer.socket;
        socket.set_read_timeout(Some(patience))?;
        let length = socket.read(&mut raw)?;
        if length == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut raw = &raw[..length];
        let mut tls = self.writer.tls.lock().unwrap();
        while !raw.is_empty() {
            tls.read_tls(&mut raw)?;
            let state = tls.process_new_packets().map_err(io::Error::other);
            self.writer.flush(&mut tls)?;
            let start = self.pending.len();
            self.pending
                .resize(start + state?.plaintext_bytes_to_read(), 0);
            tls.reader().read_exact(&mut self.pending[start..])?;
        }
        Ok(())
    }
}

fn notice_a_lost_device(socket: &TcpStream) -> io::Result<()> {
    for (level, option, value) in [
        (IPPROTO_TCP.0, TCP_MAXRT, STREAM_LOST_SECONDS),
        (IPPROTO_TCP.0, TCP_KEEPIDLE, STREAM_QUIET_SECONDS),
        (SOL_SOCKET, SO_KEEPALIVE, 1),
    ] {
        let set = unsafe {
            setsockopt(
                SOCKET(socket.as_raw_socket() as usize),
                level,
                option,
                Some(&value.to_ne_bytes()),
            )
        };
        if set != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64
        }
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

pub fn bind(address: IpAddr) -> io::Result<TcpListener> {
    TcpListener::bind(SocketAddr::new(address, PORT))
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

pub fn computer_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".to_owned())
}

fn tidy(name: &str) -> String {
    let name = name
        .chars()
        .filter(|letter| !letter.is_control())
        .take(40)
        .collect::<String>();
    if name.trim().is_empty() {
        "Device".to_owned()
    } else {
        name.trim().to_owned()
    }
}

pub fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| io::Error::other("Windows gave no random bytes"))?;
    Ok(bytes)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    (text.len().is_multiple_of(2) && text.is_ascii()).then_some(())?;
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Networking::WinSock::getsockopt;
    use windows::core::PSTR;

    #[test]
    fn only_nearby_addresses_are_answered() {
        for near in [
            "127.0.0.1",
            "192.168.1.9",
            "10.0.2.15",
            "172.16.4.1",
            "100.101.2.3",
            "fe80::1",
            "fd00::1",
        ] {
            assert!(is_local(near.parse().unwrap()), "{near}");
        }
        for far in ["8.8.8.8", "100.10.2.3", "172.32.0.1", "2606:4700::1111"] {
            assert!(!is_local(far.parse().unwrap()), "{far}");
        }
    }

    #[test]
    fn windows_gives_a_stream_up_soon_after_its_device_is_gone() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        notice_a_lost_device(&socket).unwrap();
        let (mut seconds, mut length) = ([0; 4], 4);
        let read = unsafe {
            getsockopt(
                SOCKET(socket.as_raw_socket() as usize),
                IPPROTO_TCP.0,
                TCP_MAXRT,
                PSTR(seconds.as_mut_ptr()),
                &mut length,
            )
        };
        assert_eq!(
            (read, u32::from_ne_bytes(seconds)),
            (0, STREAM_LOST_SECONDS)
        );
    }

    #[test]
    fn a_device_with_new_rights_loses_its_old_connection() {
        let folder = std::env::temp_dir().join(format!("slate-new-rights-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let tls = tls_config(Identity::load(&folder).unwrap()).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut device = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let line = Line::new(listener.accept().unwrap().0, tls.into()).unwrap();
        let (hub, (out, lines)) = (Hub::default(), channel());
        hub.join("tablet".into(), "Tablet".into(), out.clone());
        thread::spawn(move || {
            line.writer.pump(lines);
            line.writer.close();
        });
        hub.drop_device("tablet");
        device
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        assert_eq!(device.read(&mut [0]).unwrap(), 0);
        drop(out);
    }

    #[test]
    fn a_control_never_waits_behind_a_picture() {
        let lane = |act: &str, ask: u64| lane_of(&json!({"act": act, "ask": ask}));
        assert_eq!(lane("printer.stop", 1), lane("printer.pause", 2));
        assert_ne!(lane("printer.stop", 1), lane("printer.picture", 1));
        assert_ne!(lane("game.launch", 1), lane("game.cover", 1));
        assert_ne!(lane("plex.art", 1), lane("plex.art", 2));
        assert_eq!(lane("plex.art", 1), lane("plex.art", 5));
        assert_ne!(lane("icon", 1), lane("icon", 2));
    }

    #[test]
    fn hex_round_trips_and_rejects_nonsense() {
        assert_eq!(unhex(&hex(&[0, 171, 255])), Some(vec![0, 171, 255]));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }

    #[test]
    fn device_names_cannot_carry_control_characters() {
        assert_eq!(tidy(" Tab\r\nS9 "), "TabS9");
        assert_eq!(tidy("\n"), "Device");
    }
}
