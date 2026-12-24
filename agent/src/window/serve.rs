use super::{LINGER, SHARE, State, UNSHARE, http, pc};
use crate::server::{Server, hex, random};
use crate::tray;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
};
use windows::core::{HSTRING, w};

const STARTING: Duration = Duration::from_secs(30);
const PATIENCE: Duration = Duration::from_secs(10);
macro_rules! words {
    ($($code:literal),*) => {
        [$((
            concat!("/lang/", $code, ".json"),
            include_str!(concat!("../../../android/app/src/main/assets/lang/", $code, ".json")),
        )),*]
    };
}
const WORDS: [(&str, &str); 24] = words!(
    "ar", "cs", "de", "el", "es", "fa", "fr", "hi", "id", "it", "ja", "ko", "nl", "pl", "pt",
    "pt-BR", "ro", "ru", "th", "tr", "uk", "vi", "zh", "zh-Hant"
);
const PAGES: [(&str, &str, &str); 15] = [
    (
        "/lang.js",
        "text/javascript; charset=utf-8",
        include_str!("lang.js"),
    ),
    (
        "/pad.js",
        "text/javascript; charset=utf-8",
        include_str!("pad.js"),
    ),
    (
        "/routines.js",
        "text/javascript; charset=utf-8",
        include_str!("routines.js"),
    ),
    (
        "/senses.js",
        "text/javascript; charset=utf-8",
        include_str!("senses.js"),
    ),
    (
        "/steps.js",
        "text/javascript; charset=utf-8",
        include_str!("steps.js"),
    ),
    (
        "/voice.js",
        "text/javascript; charset=utf-8",
        include_str!("voice.js"),
    ),
    ("/", "text/html; charset=utf-8", include_str!("index.html")),
    (
        "/app-code.svg",
        "image/svg+xml",
        include_str!("app-code.svg"),
    ),
    (
        "/style.css",
        "text/css; charset=utf-8",
        include_str!("style.css"),
    ),
    (
        "/app.js",
        "text/javascript; charset=utf-8",
        include_str!("app.js"),
    ),
    (
        "/board.js",
        "text/javascript; charset=utf-8",
        include_str!("board.js"),
    ),
    (
        "/pc.js",
        "text/javascript; charset=utf-8",
        include_str!("pc.js"),
    ),
    (
        "/lists.js",
        "text/javascript; charset=utf-8",
        include_str!("lists.js"),
    ),
    (
        "/mods.js",
        "text/javascript; charset=utf-8",
        include_str!("mods.js"),
    ),
    (
        "/web.js",
        "text/javascript; charset=utf-8",
        include_str!("web.js"),
    ),
];

pub struct Session {
    number: u64,
    port: u16,
    secret: String,
    ticket: Option<String>,
    streams: usize,
    quiet: Instant,
    patience: Duration,
}

#[derive(Debug, PartialEq)]
enum Admit {
    Refused,
    Ticket,
    Known,
}

fn admit(request: &http::Request, host: &str, secret: &str, ticket: Option<&str>) -> Admit {
    let origin = request.header("origin");
    if request.header("host") != Some(host)
        || origin.is_some_and(|origin| origin != format!("http://{host}"))
        || request.method == "POST" && origin.is_none()
    {
        return Admit::Refused;
    }
    if request.method == "GET"
        && ticket.is_some_and(|ticket| request.target == format!("/?key={ticket}"))
    {
        return Admit::Ticket;
    }
    let cookie = format!("slate={secret}");
    if request
        .header("cookie")
        .is_some_and(|cookies| cookies.split(';').any(|one| one.trim() == cookie))
    {
        Admit::Known
    } else {
        Admit::Refused
    }
}

pub fn open(server: &Arc<Server>) {
    match start(server) {
        Ok((url, shown)) => {
            if !(shown && raise()) {
                launch(server, &url);
            }
        }
        Err(error) => tray::alert(&format!("Slate could not open its window.\n\n{error}")),
    }
}

pub(super) fn start(server: &Arc<Server>) -> io::Result<(String, bool)> {
    let window = &server.window;
    let ticket = hex(&random::<32>()?);
    let mut state = window.state.lock().unwrap();
    let url = |port| format!("http://127.0.0.1:{port}/?key={ticket}");
    if let Some(session) = &mut state.session {
        session.ticket = Some(ticket.clone());
        session.quiet = Instant::now();
        return Ok((url(session.port), session.streams > 0));
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    state.sessions += 1;
    let number = state.sessions;
    state.session = Some(Session {
        number,
        port,
        secret: hex(&random::<32>()?),
        ticket: Some(ticket.clone()),
        streams: 0,
        quiet: Instant::now(),
        patience: STARTING,
    });
    drop(state);
    server.hub.broadcast(SHARE.into());
    let (out, lines) = channel();
    let client = server.hub.join(String::new(), String::new(), out);
    server
        .hub
        .watch(client, &json!({"rules": 1000, "off": 1000}));
    let heard = server.clone();
    thread::spawn(move || follow_topics(&heard, lines));
    let serving = server.clone();
    thread::spawn(move || {
        for socket in listener.incoming() {
            if !live(&serving.window.state.lock().unwrap(), number) {
                return;
            }
            let Ok(socket) = socket else { continue };
            let server = serving.clone();
            thread::spawn(move || handle(&server, number, socket));
        }
    });
    let watching = server.clone();
    thread::spawn(move || {
        watch(&watching, number, port);
        watching.hub.leave(client);
    });
    Ok((url(port), false))
}

fn follow_topics(server: &Server, lines: Receiver<Arc<str>>) {
    for line in lines {
        match serde_json::from_str::<Value>(&line)
            .ok()
            .and_then(|line| line["k"].as_str().map(str::to_owned))
            .as_deref()
        {
            Some("rules") => server.window.change(|state| state.pc += 1),
            Some("off") => server.window.tablets_changed(),
            _ => {}
        }
    }
}

fn live(state: &State, number: u64) -> bool {
    state
        .session
        .as_ref()
        .is_some_and(|session| session.number == number)
}

fn watch(server: &Server, number: u64, port: u16) {
    loop {
        thread::sleep(Duration::from_millis(500));
        let mut state = server.window.state.lock().unwrap();
        let gone = state.session.as_ref().is_some_and(|session| {
            session.number == number
                && session.streams == 0
                && session.quiet.elapsed() > session.patience
        });
        if gone {
            state.session = None;
            state.closed = Some(Instant::now());
            state.unwatched = false;
            state.pictures.clear();
            break;
        }
        if !live(&state, number) {
            return;
        }
    }
    server.hub.broadcast(UNSHARE.into());
    let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, port));
}

fn handle(server: &Server, number: u64, mut socket: TcpStream) -> io::Result<()> {
    socket.set_read_timeout(Some(PATIENCE))?;
    socket.set_write_timeout(Some(PATIENCE))?;
    let request = http::read(&mut socket)?;
    let (admitted, secret) = {
        let mut state = server.window.state.lock().unwrap();
        let Some(session) = state
            .session
            .as_mut()
            .filter(|session| session.number == number)
        else {
            return Ok(());
        };
        let admitted = admit(
            &request,
            &format!("127.0.0.1:{}", session.port),
            &session.secret,
            session.ticket.as_deref(),
        );
        if admitted == Admit::Ticket {
            session.ticket = None;
        }
        (admitted, session.secret.clone())
    };
    let plain = "text/plain; charset=utf-8";
    match admitted {
        Admit::Refused => http::respond(
            &mut socket,
            "403 Forbidden",
            plain,
            "",
            b"Open Slate from its tray icon.",
        ),
        Admit::Ticket => http::respond(
            &mut socket,
            "303 See Other",
            plain,
            &format!(
                "Location: /\r\nSet-Cookie: slate={secret}; HttpOnly; SameSite=Strict; Path=/\r\n"
            ),
            b"",
        ),
        Admit::Known => match (request.method.as_str(), request.target.as_str()) {
            ("GET", "/events") => follow(server, number, socket),
            ("GET", path) => match PAGES
                .iter()
                .copied()
                .find(|page| page.0 == path)
                .or_else(|| {
                    WORDS
                        .iter()
                        .find(|words| words.0 == path)
                        .map(|words| (words.0, "application/json", words.1))
                }) {
                Some((_, kind, body)) => {
                    http::respond(&mut socket, "200 OK", kind, "", body.as_bytes())
                }
                None => http::respond(&mut socket, "404 Not Found", plain, "", b""),
            },
            ("POST", path @ ("/pc" | "/desk")) => {
                let done = serde_json::from_slice::<Value>(&request.body)
                    .map_err(|error| error.to_string())
                    .and_then(|body| {
                        if path == "/pc" {
                            pc::act(server, &body)
                        } else {
                            server.boards.window(
                                server,
                                body["device"].as_str().unwrap_or_default(),
                                &body["op"],
                            )
                        }
                    });
                let reply = match done {
                    Ok(value) => json!({"ok": true, "v": value}),
                    Err(error) => json!({"ok": false, "error": error}),
                };
                http::respond(
                    &mut socket,
                    "200 OK",
                    "application/json",
                    "",
                    reply.to_string().as_bytes(),
                )
            }
            _ => http::respond(&mut socket, "404 Not Found", plain, "", b""),
        },
    }
}

fn follow(server: &Server, number: u64, mut socket: TcpStream) -> io::Result<()> {
    let window = &server.window;
    window.change(|state| {
        if let Some(session) = state.session.as_mut() {
            session.streams += 1;
        }
    });
    let sent = send_changes(server, number, &mut socket);
    window.change(|state| {
        if let Some(session) = state
            .session
            .as_mut()
            .filter(|session| session.number == number)
        {
            session.streams -= 1;
            session.quiet = Instant::now();
            session.patience = LINGER;
        }
    });
    sent
}

fn send_changes(server: &Server, number: u64, socket: &mut TcpStream) -> io::Result<()> {
    let window = &server.window;
    http::stream(socket)?;
    let mut seen = [None; 4];
    let mut common = String::new();
    let mut sent = Vec::new();
    let mut pictured = HashMap::<String, Arc<str>>::new();
    loop {
        let (now, pictures) = {
            let state = window.state.lock().unwrap();
            let (state, _) = window
                .changed
                .wait_timeout_while(state, Duration::from_secs(1), |state| {
                    live(state, number)
                        && seen == [state.pc, state.desk, state.turned, state.pictured].map(Some)
                })
                .unwrap();
            if !live(&state, number) {
                return Ok(());
            }
            (
                [state.pc, state.desk, state.turned, state.pictured],
                state.pictures.clone(),
            )
        };
        let mut out = String::new();
        let mut event = |name: &str, data: &str| {
            out.push_str(&format!("event: {name}\ndata: {data}\n\n"));
        };
        if seen[0] != Some(now[0]) {
            event("pc", &pc::state(server).to_string());
        }
        if seen[1] != Some(now[1]) {
            let next = server.boards.common(server).to_string();
            if next != common {
                event("catalogue", &next);
                common = next;
            }
            if let Some(changed) = unsent(desks(server), &mut sent) {
                event("desk", &changed);
            }
        }
        if seen[2].is_some() && seen[2] != Some(now[2]) {
            event("shown", &server.boards.shown().to_string());
        }
        for (device, picture) in pictures {
            if pictured
                .get(&device)
                .is_none_or(|known| !Arc::ptr_eq(known, &picture))
            {
                event("picture", &picture);
                pictured.insert(device, picture);
            }
        }
        seen = now.map(Some);
        if out.is_empty() {
            out.push_str(":\n\n");
        }
        socket.write_all(out.as_bytes())?;
    }
}

pub(super) fn unsent(
    desks: Vec<(String, String)>,
    sent: &mut Vec<(String, String)>,
) -> Option<String> {
    if desks == *sent {
        return None;
    }
    let list: Vec<String> = desks
        .iter()
        .map(|desk| {
            if sent.contains(desk) {
                json!({"id": desk.0}).to_string()
            } else {
                desk.1.clone()
            }
        })
        .collect();
    *sent = desks;
    Some(format!("[{}]", list.join(",")))
}

fn desks(server: &Server) -> Vec<(String, String)> {
    let connected = server.hub.devices();
    let devices = server.config.read(|settings| settings.devices.clone());
    let layouts = server.boards.layouts();
    devices
        .iter()
        .map(|device| {
            let desk = json!({
                "id": device.id,
                "name": device.name,
                "live": connected.contains(&device.id),
                "desk": server.boards.document(server, &device.id),
                "others": layouts
                    .iter()
                    .filter(|(id, _)| *id != device.id)
                    .map(|(id, name)| {
                        let paired = devices.iter().find(|known| known.id == *id);
                        let name = paired.map_or_else(|| format!("{name} (forgotten)"), |known| known.name.clone());
                        json!([id, name])
                    })
                    .collect::<Vec<_>>(),
            });
            (device.id.clone(), desk.to_string())
        })
        .collect()
}

fn raise() -> bool {
    unsafe {
        let Ok(found) = FindWindowW(w!("Chrome_WidgetWin_1"), w!("Slate")) else {
            return false;
        };
        if IsIconic(found).as_bool() {
            let _ = ShowWindow(found, SW_RESTORE);
        }
        SetForegroundWindow(found).as_bool()
    }
}

fn launch(server: &Server, url: &str) {
    let profile = server.config.folder().join("window");
    let arguments = format!(
        "--app={url} --user-data-dir=\"{}\" --no-first-run --no-default-browser-check --disable-sync --disable-features=msImplicitSignin --window-size=1280,820",
        profile.display()
    );
    let started = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("msedge.exe"),
            &HSTRING::from(arguments),
            None,
            SW_SHOWNORMAL,
        )
    };
    if started.0 as usize <= 32 {
        tray::alert("Slate shows its window with Microsoft Edge, and Edge did not start.");
    }
}

#[cfg(test)]
mod admit_tests {
    use super::*;

    fn asked(method: &str, target: &str, headers: &str) -> Admit {
        let text = format!("{method} {target} HTTP/1.1\r\n{headers}\r\n");
        let request = http::read(&mut text.as_bytes()).unwrap();
        admit(&request, "127.0.0.1:5", "secret", Some("once"))
    }

    #[test]
    fn only_this_page_on_this_address_gets_in() {
        let host = "Host: 127.0.0.1:5\r\n";
        let cookie = "Cookie: a=b; slate=secret\r\n";
        let origin = "Origin: http://127.0.0.1:5\r\n";
        assert_eq!(asked("GET", "/?key=once", host), Admit::Ticket);
        assert_eq!(asked("GET", "/?key=other", host), Admit::Refused);
        assert_eq!(asked("GET", "/", host), Admit::Refused);
        assert_eq!(asked("GET", "/", &format!("{host}{cookie}")), Admit::Known);
        assert_eq!(
            asked("GET", "/", &format!("Host: evil.test:5\r\n{cookie}")),
            Admit::Refused
        );
        assert_eq!(
            asked("POST", "/pc", &format!("{host}{cookie}")),
            Admit::Refused
        );
        assert_eq!(
            asked("POST", "/pc", &format!("{host}{cookie}{origin}")),
            Admit::Known
        );
        assert_eq!(
            asked(
                "POST",
                "/pc",
                &format!("{host}{cookie}Origin: http://evil.test\r\n")
            ),
            Admit::Refused
        );
        assert_eq!(
            asked("GET", "/", &format!("{host}Cookie: slate=secretive\r\n")),
            Admit::Refused
        );
    }
}
