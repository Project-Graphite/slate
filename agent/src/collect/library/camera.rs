use super::onvif::{Mover, Onvif};
use super::picture::{self, Frame};
use super::{agent, identifier, in_background, said};
use crate::actions::CREATE_NO_WINDOW;
use crate::apps::base64;
use crate::config::Config;
use crate::registry::Registry;
use crate::server::{hex, random};
use crate::services::{Account, Ask, Field, Service};
use crate::tls;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EnumDisplayMonitors, GetDC, HDC, HMONITOR, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::Security::Cryptography::{BCRYPT_MD5_ALG_HANDLE, BCryptHash};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, GetWindowTextW, IsIconic, IsWindowVisible,
};
use windows::core::BOOL;

const KEEP: Duration = Duration::from_secs(20);
const RETRY: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
const STALLED: Duration = Duration::from_secs(15);
const LONGEST_STREAM: Duration = Duration::from_secs(120);
const SNAPSHOT_EVERY: Duration = Duration::from_millis(400);
const LARGEST_FRAME: usize = 8 * 1024 * 1024;
const WHOLE_WINDOW: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

pub static SERVICE: Service = Service {
    id: "camera",
    name: "Camera",
    about: "IP cameras, or a screen or window of this PC, on the device",
    group: "Home",
    help: "For a camera, give its rtsp:// address, or the http:// address of its moving or still picture. With ffmpeg on this PC the PC reads RTSP, without it the device connects to the camera itself.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "Name",
            ask: Ask::Text("Front door"),
            needed: true,
        },
        Field {
            key: "kind",
            title: "What it shows",
            ask: Ask::Pick(kinds),
            needed: true,
        },
        Field {
            key: "address",
            title: "Camera address",
            ask: Ask::Text("rtsp://camera/stream1"),
            needed: false,
        },
        Field {
            key: "user",
            title: "Camera user name",
            ask: Ask::Text(""),
            needed: false,
        },
        Field {
            key: "password",
            title: "Camera password",
            ask: Ask::Secret(""),
            needed: false,
        },
        Field {
            key: "onvif",
            title: "ONVIF address, to move the camera",
            ask: Ask::Text("http://camera/onvif/device_service"),
            needed: false,
        },
        Field {
            key: "ffmpeg",
            title: "Where ffmpeg is, if not on the path",
            ask: Ask::Text(r"C:\Tools\ffmpeg\bin\ffmpeg.exe"),
            needed: false,
        },
        Field {
            key: "which",
            title: "Screen number, or part of the window's title",
            ask: Ask::Text("1"),
            needed: false,
        },
        Field {
            key: "allow",
            title: "Let paired devices see this screen or window",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &["cameras"],
    check,
};

fn kinds() -> Vec<(String, String)> {
    [
        ("camera", "An IP camera"),
        ("screen", "A screen of this PC"),
        ("window", "A window on this PC"),
    ]
    .map(|(value, title)| (value.to_owned(), title.to_owned()))
    .into()
}

struct Login {
    user: String,
    password: String,
}

impl Login {
    fn of(account: &Account) -> Self {
        Self {
            user: account.text("user").to_owned(),
            password: account.secret("password").unwrap_or_default(),
        }
    }
}

#[derive(Debug, PartialEq)]
enum View {
    Screen(usize),
    Window(String),
    Web(String),
    Stream(String),
}

fn view(account: &Account) -> Result<View, String> {
    let allowed = || {
        account
            .on("allow")
            .then_some(())
            .ok_or("Turn on “Let paired devices see this screen or window” in Slate on the PC")
    };
    let which = account.text("which");
    match account.text("kind") {
        "screen" => {
            allowed()?;
            match which {
                "" => Ok(View::Screen(1)),
                number => number
                    .parse()
                    .ok()
                    .filter(|number| *number > 0)
                    .map(View::Screen)
                    .ok_or_else(|| "Type the screen's number, such as 1".to_owned()),
            }
        }
        "window" => {
            allowed()?;
            if which.is_empty() {
                return Err("Type part of the window's title".to_owned());
            }
            Ok(View::Window(which.to_lowercase()))
        }
        _ => {
            let address = account.text("address");
            let (scheme, rest) = address
                .split_once("://")
                .ok_or("Type the camera's address, starting with rtsp:// or http://")?;
            if rest
                .split('/')
                .next()
                .is_some_and(|host| host.contains('@'))
            {
                return Err("Put the name and password in their own boxes".to_owned());
            }
            match scheme.to_ascii_lowercase().as_str() {
                "http" | "https" => Ok(View::Web(address.to_owned())),
                "rtsp" | "rtsps" => Ok(View::Stream(address.to_owned())),
                _ => Err("The address must start with rtsp:// or http://".to_owned()),
            }
        }
    }
}

fn with_login(address: &str, login: &Login) -> String {
    let encoded = |text: &str| {
        text.bytes()
            .map(|byte| {
                if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                    char::from(byte).to_string()
                } else {
                    format!("%{byte:02X}")
                }
            })
            .collect::<String>()
    };
    match address.split_once("://") {
        Some((scheme, rest)) if !login.user.is_empty() => format!(
            "{scheme}://{}:{}@{rest}",
            encoded(&login.user),
            encoded(&login.password)
        ),
        _ => address.to_owned(),
    }
}

fn ffmpeg(account: &Account) -> Option<PathBuf> {
    match account.text("ffmpeg") {
        "" => env::split_paths(&env::var_os("PATH")?)
            .map(|folder| folder.join("ffmpeg.exe"))
            .find(|path| path.is_file()),
        path => Some(PathBuf::from(path)).filter(|path| path.is_file()),
    }
}

fn check(account: &Account) -> Result<String, String> {
    let small = Frame {
        width: 320,
        height: 320,
        fill: false,
    };
    match view(account)? {
        View::Screen(number) => screen(number, small).map(|_| "The screen can be seen".to_owned()),
        View::Window(title) => window(&title, small).map(|_| "The window can be seen".to_owned()),
        View::Web(address) => {
            let mut reply = fetch(&address, &Login::of(account))?;
            next_picture(&mut reply.body_mut().as_reader(), &mut Vec::new())
                .map(|_| "The camera sent a picture".to_owned())
        }
        View::Stream(address) => {
            reach(&address)?;
            Ok(if ffmpeg(account).is_some() {
                "The camera answers. This PC reads it with ffmpeg"
            } else {
                "The camera answers. The device connects to it itself"
            }
            .to_owned())
        }
    }
}

fn reach(address: &str) -> Result<(), String> {
    let place = address
        .split_once("://")
        .and_then(|(_, rest)| rest.split('/').next())
        .unwrap_or_default();
    let (host, port) = place.rsplit_once(':').unwrap_or((place, "554"));
    let port = port.parse().map_err(|_| "The address has no valid port")?;
    tls::dial(host, port, Duration::from_secs(4))
        .map(drop)
        .map_err(|_| "The camera did not answer".to_owned())
}

fn md5(text: &str) -> String {
    let mut hash = [0; 16];
    let _ = unsafe { BCryptHash(BCRYPT_MD5_ALG_HANDLE, None, text.as_bytes(), &mut hash) };
    hex(&hash)
}

fn digest_answer(challenge: &str, login: &Login, path: &str, cnonce: &str) -> Option<String> {
    let challenge = challenge.strip_prefix("Digest ")?;
    let part = |name: &str| {
        challenge.split(',').find_map(|part| {
            let (key, value) = part.trim().split_once('=')?;
            (key == name).then(|| value.trim_matches('"'))
        })
    };
    let (realm, nonce) = (part("realm")?, part("nonce")?);
    let secret = md5(&format!("{}:{realm}:{}", login.user, login.password));
    let asked = md5(&format!("GET:{path}"));
    let mut answer = format!(
        r#"Digest username="{}", realm="{realm}", nonce="{nonce}", uri="{path}""#,
        login.user
    );
    if part("qop").is_some() {
        let response = md5(&format!("{secret}:{nonce}:00000001:{cnonce}:auth:{asked}"));
        answer += &format!(r#", qop=auth, nc=00000001, cnonce="{cnonce}", response="{response}""#);
    } else {
        let response = md5(&format!("{secret}:{nonce}:{asked}"));
        answer += &format!(r#", response="{response}""#);
    }
    if let Some(opaque) = part("opaque") {
        answer += &format!(r#", opaque="{opaque}""#);
    }
    Some(answer)
}

type Reply = ureq::http::Response<ureq::Body>;

fn fetch(address: &str, login: &Login) -> Result<Reply, String> {
    let ask = |proof: Option<String>| {
        let mut request = agent()
            .get(address)
            .config()
            .http_status_as_error(false)
            .timeout_global(Some(LONGEST_STREAM))
            .timeout_connect(Some(Duration::from_secs(5)))
            .build();
        if let Some(proof) = proof {
            request = request.header("Authorization", proof);
        }
        request.call().map_err(|error| said("The camera", error))
    };
    let mut reply = ask(None)?;
    if reply.status() == 401 && !login.user.is_empty() {
        let path = address
            .split_once("://")
            .and_then(|(_, rest)| rest.find('/').map(|at| &rest[at..]))
            .unwrap_or("/");
        let cnonce = hex(&random::<8>().map_err(|error| error.to_string())?);
        let proof = reply
            .headers()
            .get_all("WWW-Authenticate")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .find_map(|challenge| digest_answer(challenge, login, path, &cnonce))
            .unwrap_or_else(|| {
                format!(
                    "Basic {}",
                    base64(format!("{}:{}", login.user, login.password).as_bytes())
                )
            });
        reply = ask(Some(proof))?;
    }
    match reply.status().as_u16() {
        200 => Ok(reply),
        401 | 403 => Err("The camera refused the name or password".to_owned()),
        code => Err(format!("The camera answered {code}")),
    }
}

fn next_picture(from: &mut impl Read, buffer: &mut Vec<u8>) -> Result<Vec<u8>, String> {
    let find = |within: &[u8], mark: [u8; 2]| within.windows(2).position(|two| two == mark);
    let mut chunk = [0; 16 * 1024];
    loop {
        if let Some(start) = find(buffer, [0xff, 0xd8])
            && let Some(end) = find(&buffer[start..], [0xff, 0xd9])
        {
            let picture = buffer[start..start + end + 2].to_vec();
            buffer.drain(..start + end + 2);
            return Ok(picture);
        }
        if buffer.len() > LARGEST_FRAME {
            return Err("The camera sends something that is not a picture".to_owned());
        }
        match from.read(&mut chunk) {
            Ok(0) | Err(_) => return Err("The picture stopped".to_owned()),
            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
        }
    }
}

#[derive(Default)]
struct Latest {
    number: u64,
    picture: Option<Arc<Vec<u8>>>,
    trouble: Option<String>,
}

struct Feed {
    settings: BTreeMap<String, String>,
    latest: Mutex<Latest>,
    wanted: Mutex<Instant>,
}

impl Feed {
    fn wanted(&self) -> bool {
        self.wanted.lock().unwrap().elapsed() < KEEP
    }

    fn show(&self, picture: Vec<u8>) {
        let mut latest = self.latest.lock().unwrap();
        latest.number += 1;
        latest.picture = Some(Arc::new(picture));
        latest.trouble = None;
    }

    fn fail(&self, why: String) {
        let mut latest = self.latest.lock().unwrap();
        latest.picture = None;
        latest.trouble = Some(why);
    }

    fn web(&self, address: &str, login: &Login) -> Result<(), String> {
        let mut reply = fetch(address, login)?;
        let still = reply
            .headers()
            .get("Content-Type")
            .is_some_and(|kind| kind.as_bytes().starts_with(b"image/"));
        let mut reader = reply.body_mut().as_reader();
        let mut buffer = Vec::new();
        self.show(next_picture(&mut reader, &mut buffer)?);
        while !still && self.wanted() {
            let Ok(picture) = next_picture(&mut reader, &mut buffer) else {
                break;
            };
            self.show(picture);
        }
        thread::sleep(SNAPSHOT_EVERY);
        Ok(())
    }

    fn converted(self: &Arc<Self>, program: &Path, address: &str) -> Result<(), String> {
        let mut child = Command::new(program)
            .args(["-hide_banner", "-nostdin", "-loglevel", "quiet"])
            .args(["-rtsp_transport", "tcp", "-i", address])
            .args(["-an", "-sn", "-dn", "-vf", "fps=8,scale='min(1280,iw)':-2"])
            .args(["-f", "image2pipe", "-c:v", "mjpeg", "-q:v", "6", "pipe:1"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("ffmpeg did not start: {error}"))?;
        let mut pictures = child.stdout.take().ok_or("ffmpeg gave no picture")?;
        let feed = self.clone();
        let reader = thread::spawn(move || {
            let mut buffer = Vec::new();
            while let Ok(picture) = next_picture(&mut pictures, &mut buffer) {
                feed.show(picture);
            }
        });
        let mut fresh = (0, Instant::now());
        while self.wanted() && !reader.is_finished() && fresh.1.elapsed() < STALLED {
            thread::sleep(Duration::from_millis(300));
            let number = self.latest.lock().unwrap().number;
            if number != fresh.0 {
                fresh = (number, Instant::now());
            }
        }
        let ended = reader.is_finished() || fresh.1.elapsed() >= STALLED;
        let _ = child.kill();
        let _ = child.wait();
        let _ = reader.join();
        if ended {
            return Err("ffmpeg could not read the camera".to_owned());
        }
        Ok(())
    }
}

fn capture(
    area: RECT,
    frame: Frame,
    draw: impl FnOnce(HDC, HDC) -> bool,
) -> Result<Vec<u8>, String> {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    if width <= 0 || height <= 0 {
        return Err("There is nothing to show there".to_owned());
    }
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(memory, bitmap.into());
        let drawn = draw(memory, screen);
        SelectObject(memory, before);
        let picture = if drawn {
            picture::from_bitmap(bitmap, frame).map_err(|error| error.message())
        } else {
            Err("Windows did not let Slate see it".to_owned())
        };
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        picture
    }
}

unsafe extern "system" fn monitor(_: HMONITOR, _: HDC, area: *mut RECT, found: LPARAM) -> BOOL {
    unsafe { (*(found.0 as *mut Vec<RECT>)).push(*area) };
    true.into()
}

fn screen(number: usize, frame: Frame) -> Result<Vec<u8>, String> {
    let mut areas = Vec::<RECT>::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(monitor), LPARAM(&raw mut areas as isize));
    }
    areas.sort_by_key(|area| (area.left != 0 || area.top != 0, area.left, area.top));
    let area = *areas
        .get(number - 1)
        .ok_or_else(|| format!("This PC has no screen {number}"))?;
    capture(area, frame, |memory, screen| unsafe {
        BitBlt(
            memory,
            0,
            0,
            area.right - area.left,
            area.bottom - area.top,
            Some(screen),
            area.left,
            area.top,
            SRCCOPY,
        )
        .is_ok()
    })
}

unsafe extern "system" fn every(window: HWND, found: LPARAM) -> BOOL {
    unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
    true.into()
}

fn window(title: &str, frame: Frame) -> Result<Vec<u8>, String> {
    let mut windows = Vec::<HWND>::new();
    unsafe {
        let _ = EnumWindows(Some(every), LPARAM(&raw mut windows as isize));
    }
    let found = windows
        .into_iter()
        .find(|window| unsafe {
            let mut name = [0; 256];
            let length = GetWindowTextW(*window, &mut name) as usize;
            IsWindowVisible(*window).as_bool()
                && !IsIconic(*window).as_bool()
                && String::from_utf16_lossy(&name[..length])
                    .to_lowercase()
                    .contains(title)
        })
        .ok_or("No open window has that title")?;
    let mut area = RECT::default();
    unsafe { GetWindowRect(found, &mut area) }.map_err(|error| error.message())?;
    capture(area, frame, |memory, _| unsafe {
        PrintWindow(found, memory, WHOLE_WINDOW).as_bool()
    })
}

struct Cameras {
    config: Arc<Config>,
    feeds: Mutex<HashMap<String, Arc<Feed>>>,
    movers: Mutex<HashMap<String, Arc<Mover>>>,
}

impl Cameras {
    fn account(&self, message: &Value) -> Result<Account, String> {
        let id = identifier(message, "camera")?;
        self.config
            .accounts("camera")
            .into_iter()
            .find(|account| account.id == id)
            .ok_or_else(|| "That camera is no longer set up".to_owned())
    }

    fn stop(&self) {
        for (_, feed) in self.feeds.lock().unwrap().drain() {
            *feed.wanted.lock().unwrap() -= KEEP;
        }
    }

    fn feed(&self, account: &Account, view: View, program: Option<PathBuf>) -> Arc<Feed> {
        let mut feeds = self.feeds.lock().unwrap();
        if let Some(feed) = feeds.get(&account.id)
            && feed.settings == *account.values()
            && feed.wanted()
        {
            *feed.wanted.lock().unwrap() = Instant::now();
            return feed.clone();
        }
        let feed = Arc::new(Feed {
            settings: account.values().clone(),
            latest: Mutex::default(),
            wanted: Mutex::new(Instant::now()),
        });
        feeds.insert(account.id.clone(), feed.clone());
        let (running, login) = (feed.clone(), Login::of(account));
        in_background("camera", move || {
            let mut pause = RETRY;
            while running.wanted() {
                let shown = running.latest.lock().unwrap().number;
                let done = match (&view, &program) {
                    (View::Web(address), _) => running.web(address, &login),
                    (View::Stream(address), Some(program)) => {
                        running.converted(program, &with_login(address, &login))
                    }
                    _ => return,
                };
                if let Err(why) = done {
                    if running.latest.lock().unwrap().number != shown {
                        pause = RETRY;
                    }
                    running.fail(why);
                    thread::sleep(pause);
                    pause = (pause * 2).min(LONGEST_PAUSE);
                }
            }
        });
        feed
    }

    fn frame(&self, message: &Value) -> Result<Value, String> {
        let account = self.account(message)?;
        let side = |key: &str| message[key].as_u64().unwrap_or(640).min(1920) as u32;
        let frame = Frame {
            width: side("width"),
            height: side("height"),
            fill: false,
        };
        match view(&account)? {
            View::Screen(number) => Ok(json!({"image": base64(&screen(number, frame)?)})),
            View::Window(title) => Ok(json!({"image": base64(&window(&title, frame)?)})),
            View::Stream(address) if ffmpeg(&account).is_none() => {
                Ok(json!({"direct": with_login(&address, &Login::of(&account))}))
            }
            view => {
                let program = ffmpeg(&account);
                let feed = self.feed(&account, view, program);
                let (number, shown) = {
                    let latest = feed.latest.lock().unwrap();
                    if let Some(why) = &latest.trouble {
                        return Err(why.clone());
                    }
                    (latest.number, latest.picture.clone())
                };
                match shown {
                    Some(bytes) if message["after"].as_u64() != Some(number) => {
                        let shrunk = picture::from_bytes(&bytes, frame)
                            .map_err(|_| "The camera sent a broken picture".to_owned())?;
                        Ok(json!({"image": base64(&shrunk), "number": number}))
                    }
                    Some(_) => Ok(json!({"number": number})),
                    None => Ok(json!({})),
                }
            }
        }
    }

    fn movement(&self, message: &Value, speed: Option<[f64; 3]>) -> Result<(), String> {
        let account = self.account(message)?;
        let address = account.text("onvif");
        if address.is_empty() {
            return Err("This camera has no ONVIF address".to_owned());
        }
        let login = Login::of(&account);
        let onvif = Onvif {
            address: address.to_owned(),
            user: login.user,
            password: login.password,
        };
        let known = self.movers.lock().unwrap().get(address).cloned();
        let mover = match known {
            Some(mover) => mover,
            None => {
                let mover = Arc::new(onvif.mover()?);
                self.movers
                    .lock()
                    .unwrap()
                    .insert(address.to_owned(), mover.clone());
                mover
            }
        };
        onvif.movement(&mover, speed)
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        let speed = |key: &str| message[key].as_f64().unwrap_or_default().clamp(-1., 1.);
        match message["act"].as_str().unwrap_or_default() {
            "camera.frame" => self.frame(message),
            "camera.move" => self
                .movement(message, Some([speed("x"), speed("y"), speed("zoom")]))
                .map(|()| Value::Null),
            "camera.stop" => self.movement(message, None).map(|()| Value::Null),
            action => Err(format!("unknown camera action {action}")),
        }
    }
}

fn list(config: &Config) -> Value {
    config
        .accounts("camera")
        .iter()
        .map(|account| {
            json!({
                "id": account.id,
                "name": account.text("name"),
                "moves": !account.text("onvif").is_empty(),
            })
        })
        .collect()
}

pub fn register(registry: &mut Registry) {
    registry.service(&SERVICE);
    let config = registry.config.clone();
    registry.topic("cameras", move |hub| {
        hub.collect("cameras", Duration::from_secs(5), move || {
            Some(list(&config))
        })
    });
    let cameras = Arc::new(Cameras {
        config: registry.config.clone(),
        feeds: Mutex::default(),
        movers: Mutex::default(),
    });
    let feeding = cameras.clone();
    registry.switched("cameras", move |on| {
        if !on {
            feeding.stop();
        }
    });
    registry.family("camera", &[], move |message| cameras.act(message));
}

#[cfg(test)]
mod tests {
    use super::super::fake;
    use super::*;
    use crate::services::Entry;
    use std::io::Write;
    use std::net::TcpListener;

    fn camera(values: &[(&str, &str)]) -> Account {
        let folder = env::temp_dir().join(format!(
            "slate-camera-{}-{}",
            std::process::id(),
            hex(&random::<6>().unwrap())
        ));
        let config = Config::at(folder.clone()).unwrap();
        config
            .update(|settings| {
                settings.services.insert(
                    "camera".to_owned(),
                    vec![Entry {
                        id: "one".to_owned(),
                        values: values
                            .iter()
                            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                            .collect(),
                    }],
                );
            })
            .unwrap();
        let account = config.account("camera").unwrap();
        std::fs::remove_dir_all(folder).unwrap();
        account
    }

    #[test]
    fn the_screen_is_shown_only_when_allowed_and_addresses_carry_no_login() {
        assert!(view(&camera(&[("kind", "screen")])).is_err());
        assert_eq!(
            view(&camera(&[("kind", "screen"), ("allow", "yes")])),
            Ok(View::Screen(1))
        );
        for bad in ["file:///c", "rtsp://me:secret@cam/1", "cam/1"] {
            assert!(view(&camera(&[("address", bad)])).is_err(), "{bad}");
        }
        let login = Login {
            user: "a b".to_owned(),
            password: "p@ss".to_owned(),
        };
        assert_eq!(
            with_login("rtsp://cam/1", &login),
            "rtsp://a%20b:p%40ss@cam/1"
        );
    }

    #[test]
    fn a_digest_login_is_answered_as_the_standard_says() {
        let login = Login {
            user: "Mufasa".to_owned(),
            password: "Circle Of Life".to_owned(),
        };
        let answer = digest_answer(
            r#"Digest realm="testrealm@host.com", qop="auth", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093", opaque="x""#,
            &login,
            "/dir/index.html",
            "0a4f113b",
        )
        .unwrap();
        assert!(
            answer.contains(r#"response="6629fae49393a05397450978507c4ef1""#),
            "{answer}"
        );
    }

    #[test]
    fn pictures_are_cut_out_of_a_stream_and_a_refusal_is_said() {
        let mut stream: &[u8] =
            b"--frame\r\n\r\n\xff\xd8one\xff\xd9\r\n--frame\r\n\r\n\xff\xd8two\xff\xd9";
        let mut buffer = Vec::new();
        assert_eq!(
            next_picture(&mut stream, &mut buffer).unwrap(),
            b"\xff\xd8one\xff\xd9"
        );
        assert_eq!(
            next_picture(&mut stream, &mut buffer).unwrap(),
            b"\xff\xd8two\xff\xd9"
        );
        assert!(next_picture(&mut stream, &mut buffer).is_err());
        let (address, _heard) = fake::server(|_| (401, String::new()));
        let nobody = Login {
            user: String::new(),
            password: String::new(),
        };
        assert_eq!(
            fetch(&address, &nobody).map(drop),
            Err("The camera refused the name or password".to_owned())
        );
    }

    #[test]
    fn a_feed_outlives_the_slowest_rate_a_device_asks_at() {
        let feed = Feed {
            settings: BTreeMap::new(),
            latest: Mutex::default(),
            wanted: Mutex::new(Instant::now() - Duration::from_secs(11)),
        };
        assert!(feed.wanted());
    }

    #[test]
    fn a_camera_that_hangs_up_after_a_picture_keeps_it() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]).unwrap();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=frame\r\nConnection: close\r\n\r\n--frame\r\n\r\n\xff\xd8one\xff\xd9")
                .unwrap();
        });
        let feed = Feed {
            settings: BTreeMap::new(),
            latest: Mutex::default(),
            wanted: Mutex::new(Instant::now()),
        };
        let nobody = Login {
            user: String::new(),
            password: String::new(),
        };
        assert_eq!(feed.web(&address, &nobody), Ok(()));
        let latest = feed.latest.lock().unwrap();
        assert_eq!(
            latest.picture.as_deref().map(Vec::as_slice),
            Some(&b"\xff\xd8one\xff\xd9"[..])
        );
    }

    #[test]
    fn switching_cameras_off_lets_every_feed_end() {
        let folder = env::temp_dir().join(format!("slate-camera-off-{}", std::process::id()));
        let feed = Arc::new(Feed {
            settings: BTreeMap::new(),
            latest: Mutex::default(),
            wanted: Mutex::new(Instant::now()),
        });
        let cameras = Cameras {
            config: Arc::new(Config::at(folder.clone()).unwrap()),
            feeds: Mutex::new([("door".to_owned(), feed.clone())].into()),
            movers: Mutex::default(),
        };
        assert!(feed.wanted());
        cameras.stop();
        assert!(!feed.wanted() && cameras.feeds.lock().unwrap().is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
