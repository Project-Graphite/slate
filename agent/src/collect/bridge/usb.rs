use crate::actions::CREATE_NO_WINDOW;
use crate::config::{Config, Usb};
use crate::icons;
use crate::mods::{DEVICES, Mod, usb_health};
use crate::registry::Registry;
use crate::server::PORT;
use crate::wait::until;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use std::{env, thread};

const EVERY: Duration = Duration::from_secs(10);
const RARELY: Duration = Duration::from_secs(60);
const PACKAGE: &str = "Slate.apk";
const APP: &str = "com.projectgraphite.slate";
const TRACK: &[u8] = b"0014host:track-devices-l";

static USB: Mod = Mod::new(
    DEVICES,
    "usb",
    "USB cable",
    "Automatically connects devices over USB",
    icons::LINK,
    &[],
    &[],
)
.checked(usb_health);

type Adb<'a> = dyn Fn(&[&str]) -> Result<String, String> + 'a;

struct State {
    status: String,
    listing: Option<String>,
    found: Vec<Value>,
    again: bool,
    changes: u64,
}

static STATE: Mutex<State> = Mutex::new(State {
    status: String::new(),
    listing: None,
    found: Vec::new(),
    again: false,
    changes: 0,
});
static CHANGED: Condvar = Condvar::new();

fn locate(folder: &str, variable: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let inside = |root: &str, path: &str| variable(root).map(|root| Path::new(&root).join(path));
    let chosen = folder.trim().trim_matches('"');
    let candidates = if chosen.is_empty() {
        variable("PATH")
            .iter()
            .flat_map(|path| env::split_paths(path).collect::<Vec<_>>())
            .map(|folder| folder.join("adb.exe"))
            .chain(inside("ANDROID_HOME", r"platform-tools\adb.exe"))
            .chain(inside("ANDROID_SDK_ROOT", r"platform-tools\adb.exe"))
            .chain(inside(
                "LOCALAPPDATA",
                r"Android\Sdk\platform-tools\adb.exe",
            ))
            .collect()
    } else {
        vec![
            Path::new(chosen).join("adb.exe"),
            Path::new(chosen).join(r"platform-tools\adb.exe"),
        ]
    };
    candidates.into_iter().find(|path| path.is_file())
}

fn wireless(address: &str) -> Result<SocketAddrV4, String> {
    address
        .trim()
        .parse::<SocketAddrV4>()
        .ok()
        .filter(|address| address.ip().is_private() || address.ip().is_link_local())
        .ok_or_else(|| {
            "Enter the IP address and port shown on the device, for example 192.168.1.5:41234"
                .to_owned()
        })
}

fn pair(
    adb: impl FnOnce(&[&str], &str) -> Result<String, String>,
    address: &str,
    code: &str,
) -> Result<(), String> {
    let address = wireless(address)?.to_string();
    if code.len() != 6 || !code.bytes().all(|digit| digit.is_ascii_digit()) {
        return Err("The pairing code has six digits".to_owned());
    }
    adb(&["pair", &address], code)?
        .contains("Successfully paired")
        .then_some(())
        .ok_or_else(|| "The device did not accept the pairing code".to_owned())
}

fn connect(adb: &Adb, address: &str) -> Result<String, String> {
    let address = wireless(address)?.to_string();
    adb(&["connect", &address])?
        .contains("connected to")
        .then_some(address)
        .ok_or_else(|| {
            "The device did not answer. Check that Wireless debugging is on and use the address on its first screen".to_owned()
        })
}

fn command(path: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(path);
    command
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null());
    command
}

fn run(path: &Path, arguments: &[&str], patience: Duration) -> Result<String, String> {
    fed(path, arguments, "", patience)
}

fn fed(path: &Path, arguments: &[&str], input: &str, patience: Duration) -> Result<String, String> {
    let mut command = command(path, arguments);
    if !input.is_empty() {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("adb did not start: {error}"))?;
    if let Some(mut to) = child.stdin.take() {
        writeln!(to, "{input}").map_err(|error| error.to_string())?;
    }
    let mut ended = None;
    until(patience, || {
        ended = child.try_wait().ok().flatten();
        ended.is_some()
    });
    let Some(status) = ended else {
        let _ = child.kill();
        return Err("adb did not answer".to_owned());
    };
    let mut said = String::new();
    let mut failed = String::new();
    if let Some(mut out) = child.stdout.take() {
        out.read_to_string(&mut said)
            .map_err(|error| error.to_string())?;
    }
    if let Some(mut out) = child.stderr.take() {
        out.read_to_string(&mut failed)
            .map_err(|error| error.to_string())?;
    }
    if status.success() {
        Ok(said)
    } else {
        Err(failed
            .lines()
            .chain(said.lines())
            .rfind(|line| !line.trim().is_empty())
            .unwrap_or("adb failed")
            .trim()
            .to_owned())
    }
}

fn started(config: &Config) -> Result<PathBuf, String> {
    let folder = config.read(|settings| settings.usb.adb.clone());
    let path = locate(&folder, |name| env::var(name).ok()).ok_or_else(|| {
        "adb not found. Install Android SDK Platform-Tools or enter the folder path".to_owned()
    })?;
    let mut server = command(&path, &["start-server"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("adb did not start: {error}"))?;
    if !until(Duration::from_secs(20), || {
        server.try_wait().ok().flatten().is_some()
    }) {
        return Err("adb did not answer".to_owned());
    }
    Ok(path)
}

#[derive(Clone, PartialEq)]
struct Tablet {
    serial: String,
    state: String,
    model: String,
    visit: String,
}

#[derive(Clone, Debug, PartialEq)]
enum Outcome {
    Linked,
    Missing,
    Waiting,
    Failed(String),
}

impl Outcome {
    fn words(&self) -> &str {
        match self {
            Self::Linked => "USB connected",
            Self::Missing => "Slate is not installed on this device",
            Self::Waiting => "Unlock the device and allow USB debugging",
            Self::Failed(why) => why,
        }
    }
}

fn listed(listing: &str) -> Vec<Tablet> {
    listing
        .lines()
        .skip_while(|line| !line.starts_with("List of devices"))
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?.to_owned();
            let state = parts.next()?.to_owned();
            let mut named = |name: &str| {
                parts
                    .find_map(|part| part.strip_prefix(name))
                    .unwrap_or_default()
            };
            Some(Tablet {
                serial,
                state,
                model: named("model:").replace('_', " "),
                visit: named("transport_id:").to_owned(),
            })
        })
        .collect()
}

fn cabled(listing: &str) -> Vec<Tablet> {
    listed(listing)
        .into_iter()
        .filter(|tablet| {
            !(tablet.serial.contains(':')
                || tablet.serial.starts_with("adb-")
                || tablet.serial.starts_with("emulator-"))
        })
        .collect()
}

fn ignore(usb: &mut Usb, serial: &str, on: bool) {
    usb.ignored.retain(|held| held != serial);
    if on {
        usb.ignored.push(serial.to_owned());
        if usb.serial == serial {
            usb.serial.clear();
        }
    }
}

fn ready(adb: &Adb, serial: &str) -> Result<(), String> {
    if serial.is_empty() {
        return Err("Select a device first".to_owned());
    }
    let found = listed(&adb(&["devices", "-l"])?)
        .into_iter()
        .find(|tablet| tablet.serial == serial)
        .ok_or("The chosen device is not connected")?;
    match found.state.as_str() {
        "device" => Ok(()),
        "unauthorized" => Err("Allow USB debugging on the device".to_owned()),
        state => Err(format!("The device is {state}")),
    }
}

fn rule() -> String {
    format!("tcp:{PORT}")
}

fn ruled(adb: &Adb, serial: &str) -> Result<bool, String> {
    let pair = format!("{} {}", rule(), rule());
    Ok(adb(&["-s", serial, "reverse", "--list"])?
        .lines()
        .any(|line| line.trim().ends_with(&pair)))
}

fn link(adb: &Adb, serial: &str) -> Result<(), String> {
    ready(adb, serial)?;
    if !ruled(adb, serial)? {
        adb(&["-s", serial, "reverse", &rule(), &rule()])?;
        if !ruled(adb, serial)? {
            return Err("The adb connection was lost".to_owned());
        }
    }
    Ok(())
}

fn unlink(adb: &Adb, serial: &str) -> Result<(), String> {
    ready(adb, serial)?;
    if ruled(adb, serial)? {
        adb(&["-s", serial, "reverse", "--remove", &rule()])?;
    }
    Ok(())
}

fn install(adb: &Adb, serial: &str, package: &Path) -> Result<(), String> {
    if !package.is_file() {
        return Err(format!("Place {PACKAGE} in the same folder as Slate.exe"));
    }
    ready(adb, serial)?;
    let package = package.to_str().ok_or("The folder's name cannot be read")?;
    let said = adb(&["-s", serial, "install", "-r", package])?;
    said.contains("Success")
        .then_some(())
        .ok_or_else(|| "The device did not install Slate".to_owned())
}

fn open(adb: &Adb, serial: &str) -> Result<(), String> {
    adb(&[
        "-s",
        serial,
        "shell",
        "am",
        "start",
        "-n",
        &format!("{APP}/.MainActivity"),
    ])
    .map(drop)
}

fn pause(changes: u64, time: Option<Duration>) {
    let state = STATE.lock().unwrap();
    let same = |state: &mut State| state.changes == changes;
    match time {
        Some(time) => drop(CHANGED.wait_timeout_while(state, time, same).unwrap()),
        None => drop(CHANGED.wait_while(state, same).unwrap()),
    }
}

fn told(from: &mut impl Read) -> io::Result<String> {
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let length =
        usize::from_str_radix(&String::from_utf8_lossy(&length), 16).map_err(io::Error::other)?;
    let mut text = vec![0; length];
    from.read_exact(&mut text)?;
    Ok(format!(
        "List of devices\n{}",
        String::from_utf8_lossy(&text)
    ))
}

fn hear(listing: Option<String>) {
    STATE.lock().unwrap().listing = listing;
    changed();
}

fn track() -> io::Result<TcpStream> {
    let port = env::var("ANDROID_ADB_SERVER_PORT")
        .ok()
        .and_then(|port| port.parse().ok())
        .unwrap_or(5037);
    let mut server = TcpStream::connect_timeout(
        &SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into(),
        Duration::from_secs(1),
    )?;
    server.set_read_timeout(Some(EVERY))?;
    server.write_all(TRACK)?;
    let mut answer = [0; 4];
    server.read_exact(&mut answer)?;
    if answer != *b"OKAY" {
        return Err(io::Error::other(
            "Update Android SDK Platform-Tools to get a newer version of adb",
        ));
    }
    let first = told(&mut server)?;
    server.set_read_timeout(None)?;
    let ours = server.try_clone()?;
    hear(Some(first));
    thread::spawn(move || {
        while let Ok(listing) = told(&mut server) {
            hear(Some(listing));
        }
        thread::sleep(Duration::from_secs(2));
        hear(None);
    });
    Ok(ours)
}

fn settle(adb: &Adb, tablet: &Tablet) -> Outcome {
    match tablet.state.as_str() {
        "device" => {}
        "unauthorized" | "authorizing" => return Outcome::Waiting,
        state => return Outcome::Failed(format!("Device status: {state}")),
    }
    if !adb(&["-s", &tablet.serial, "shell", "pm", "path", APP])
        .is_ok_and(|path| path.starts_with("package:"))
    {
        return Outcome::Missing;
    }
    match link(adb, &tablet.serial) {
        Ok(()) => Outcome::Linked,
        Err(why) => Outcome::Failed(why),
    }
}

fn wanted(listing: &str, usb: &Usb) -> Vec<Tablet> {
    cabled(listing)
        .into_iter()
        .filter(|tablet| !usb.ignored.contains(&tablet.serial))
        .chain(
            listed(listing)
                .into_iter()
                .filter(|tablet| wireless(&usb.serial).is_ok() && tablet.serial == usb.serial),
        )
        .collect()
}

struct Cable {
    path: PathBuf,
    server: TcpStream,
    known: HashMap<String, (Tablet, Outcome)>,
}

impl Cable {
    fn plug(config: &Config) -> Result<Self, String> {
        let path = started(config)?;
        Ok(Self {
            path,
            server: track().map_err(|error| format!("adb did not answer: {error}"))?,
            known: HashMap::new(),
        })
    }

    fn follow(&mut self, usb: &Usb, listing: &str, again: bool) {
        let adb = |arguments: &[&str]| run(&self.path, arguments, EVERY);
        let now = wanted(listing, usb);
        self.known.retain(|_, (tablet, _)| now.contains(tablet));
        for tablet in now {
            let before = self.known.get(&tablet.serial).map(|(_, outcome)| outcome);
            let linked = before == Some(&Outcome::Linked);
            if !again && (linked || before == Some(&Outcome::Waiting)) {
                continue;
            }
            let outcome = settle(&adb, &tablet);
            if outcome == Outcome::Linked
                && !linked
                && usb.open
                && let Err(why) = open(&adb, &tablet.serial)
            {
                crate::log::write(&format!("usb: {why}"));
            }
            self.known.insert(tablet.serial.clone(), (tablet, outcome));
        }
        if wireless(&usb.serial).is_ok() && !self.known.contains_key(&usb.serial) {
            let _ = connect(&adb, &usb.serial);
        }
    }

    fn patience(&self, usb: &Usb) -> Option<Duration> {
        let any =
            |test: fn(&Outcome) -> bool| self.known.values().any(|(_, outcome)| test(outcome));
        if any(|outcome| matches!(outcome, Outcome::Failed(_)))
            || wireless(&usb.serial).is_ok() && !self.known.contains_key(&usb.serial)
        {
            Some(EVERY)
        } else {
            any(|outcome| *outcome == Outcome::Missing).then_some(RARELY)
        }
    }

    fn unplug(self) {
        let adb = |arguments: &[&str]| run(&self.path, arguments, EVERY);
        for (serial, (_, outcome)) in &self.known {
            if *outcome == Outcome::Linked
                && let Err(why) = unlink(&adb, serial)
            {
                crate::log::write(&format!("usb: {why}"));
            }
        }
        let _ = self.server.shutdown(Shutdown::Both);
    }
}

fn keep(config: &Config, shown: impl Fn()) -> ! {
    let mut cable = None::<Cable>;
    loop {
        let (changes, again, listing) = {
            let mut state = STATE.lock().unwrap();
            (
                state.changes,
                std::mem::take(&mut state.again),
                state.listing.clone(),
            )
        };
        let usb = config.read(|settings| settings.usb.clone());
        let mut status = String::new();
        let mut patience = None;
        if !usb.on {
            if let Some(cable) = cable.take() {
                cable.unplug();
            }
        } else if let (Some(cable), Some(listing)) = (&mut cable, &listing) {
            cable.follow(&usb, listing, again);
            patience = cable.patience(&usb);
        } else {
            match Cable::plug(config) {
                Ok(plugged) => cable = Some(plugged),
                Err(why) => {
                    cable = None;
                    status = why;
                    patience = Some(EVERY);
                }
            }
        }
        let mut found = cable
            .iter()
            .flat_map(|cable| cable.known.values())
            .map(|(tablet, outcome)| {
                json!({
                    "serial": tablet.serial,
                    "model": tablet.model,
                    "linked": *outcome == Outcome::Linked,
                    "missing": *outcome == Outcome::Missing,
                    "said": outcome.words(),
                })
            })
            .collect::<Vec<_>>();
        found.sort_by_key(|found| found["serial"].to_string());
        let mut state = STATE.lock().unwrap();
        let new = state.status != status || state.found != found;
        state.status = status;
        state.found = found;
        drop(state);
        if new {
            shown();
        }
        pause(changes, patience);
    }
}

pub fn by() -> &'static str {
    let state = STATE.lock().unwrap();
    if state.listing.as_ref().is_some_and(|listing| {
        cabled(listing)
            .iter()
            .any(|tablet| tablet.state == "device")
    }) {
        "usb"
    } else {
        "adb"
    }
}

pub fn health() -> Result<String, String> {
    let state = STATE.lock().unwrap();
    if !state.status.is_empty() {
        return Err(state.status.clone());
    }
    let said = |linked: bool| {
        state
            .found
            .iter()
            .filter(|found| found["linked"] == linked)
            .map(|found| {
                format!(
                    "{}: {}",
                    found["model"].as_str().unwrap_or_default(),
                    found["said"].as_str().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join(". ")
    };
    match (said(true), said(false)) {
        (linked, other) if linked.is_empty() && other.is_empty() => {
            Ok("Waiting for a USB connection".to_owned())
        }
        (linked, other) if linked.is_empty() => Err(other),
        (linked, _) => Ok(linked),
    }
}

pub fn check_again() {
    STATE.lock().unwrap().again = true;
    changed();
}

fn changed() {
    STATE.lock().unwrap().changes += 1;
    CHANGED.notify_all();
}

pub fn state(config: &Config) -> Value {
    let Usb {
        on,
        adb,
        serial,
        ignored,
        open,
    } = config.read(|settings| settings.usb.clone());
    let package = env::current_exe().is_ok_and(|program| program.with_file_name(PACKAGE).is_file());
    let state = STATE.lock().unwrap();
    json!({"on": on, "adb": adb, "serial": serial, "ignored": ignored, "open": open, "package": package, "status": state.status, "found": state.found})
}

pub fn window(config: &Config, body: &Value) -> Result<String, String> {
    let save = |change: &dyn Fn(&mut Usb)| {
        config
            .update(|settings| change(&mut settings.usb))
            .map_err(|error| format!("The settings were not saved: {error}"))?;
        changed();
        Ok::<_, String>(())
    };
    match body["do"].as_str().unwrap_or_default() {
        "usb.adb" => {
            let folder = body["folder"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_owned();
            save(&|usb| usb.adb.clone_from(&folder))?;
            Ok("Saved".to_owned())
        }
        "usb.ignore" => {
            let serial = body["serial"].as_str().ok_or("usb.ignore needs serial")?;
            save(&|usb| ignore(usb, serial, true))?;
            Ok("Ignored".to_owned())
        }
        "usb.heed" => {
            let serial = body["serial"].as_str().ok_or("usb.heed needs serial")?;
            save(&|usb| ignore(usb, serial, false))?;
            Ok("Shown again".to_owned())
        }
        "usb.open" => {
            let wanted = body["open"].as_bool().ok_or("usb.open needs open")?;
            save(&|usb| usb.open = wanted)?;
            Ok("Saved".to_owned())
        }
        "usb.pair" => {
            let path = started(config)?;
            pair(
                |arguments, code| fed(&path, arguments, code, EVERY),
                body["address"].as_str().unwrap_or_default(),
                body["code"].as_str().unwrap_or_default().trim(),
            )?;
            Ok(
                "Paired. Connect using the IP address and port on the main Wireless debugging screen"
                    .to_owned(),
            )
        }
        "usb.connect" => {
            let path = started(config)?;
            let address = connect(
                &|arguments: &[&str]| run(&path, arguments, EVERY),
                body["address"].as_str().unwrap_or_default(),
            )?;
            save(&|usb| usb.serial.clone_from(&address))?;
            Ok("Connected wirelessly".to_owned())
        }
        "usb.install" => {
            let path = started(config)?;
            let program = env::current_exe().map_err(|error| error.to_string())?;
            install(
                &|arguments: &[&str]| run(&path, arguments, Duration::from_secs(180)),
                body["serial"].as_str().ok_or("usb.install needs serial")?,
                &program.with_file_name(PACKAGE),
            )?;
            check_again();
            Ok("Slate is installed on the device".to_owned())
        }
        other => Err(format!("unknown USB request {other}")),
    }
}

pub fn start(config: Arc<Config>, shown: impl Fn() + Send + 'static) {
    thread::spawn(move || keep(&config, shown));
}

pub fn register(registry: &mut Registry) {
    registry.integration(&USB);
    registry.switched("usb", |_| changed());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const LISTING: &str = "List of devices attached\nTAB1 device usb:1-1 product:a model:Tab_One transport_id:1\nPHONE unauthorized usb:1-2 transport_id:2\n192.168.1.5:5555 device product:b\nemulator-5554 device\nadb-XYZ._adb-tls-connect._tcp device\n";

    struct Fake {
        asked: RefCell<Vec<String>>,
        rules: RefCell<String>,
    }

    impl Fake {
        fn new() -> Self {
            Self {
                asked: RefCell::default(),
                rules: RefCell::default(),
            }
        }

        fn answer(&self, arguments: &[&str]) -> Result<String, String> {
            let line = arguments.join(" ");
            self.asked.borrow_mut().push(line.clone());
            Ok(match arguments {
                ["devices", "-l"] => LISTING.to_owned(),
                ["-s", _, "reverse", "--list"] => self.rules.borrow().clone(),
                ["-s", _, "reverse", "--remove", _] => {
                    self.rules.borrow_mut().clear();
                    String::new()
                }
                ["-s", _, "reverse", from, to] => {
                    *self.rules.borrow_mut() = format!("UsbFfs {from} {to}\n");
                    String::new()
                }
                ["-s", _, "install", "-r", _] => "Performing Streamed Install\nSuccess\n".into(),
                _ => return Err(format!("unexpected {line}")),
            })
        }
    }

    #[test]
    fn an_ignored_device_is_never_the_chosen_one() {
        let mut usb = Usb {
            serial: "TAB1".to_owned(),
            ..Usb::default()
        };
        ignore(&mut usb, "TAB1", true);
        assert!(usb.serial.is_empty() && usb.ignored == ["TAB1"]);
        ignore(&mut usb, "TAB1", false);
        assert!(usb.ignored.is_empty());
    }

    #[test]
    fn opening_asks_adb_to_start_the_app() {
        let asked = RefCell::new(String::new());
        open(
            &|arguments: &[&str]| {
                *asked.borrow_mut() = arguments.join(" ");
                Ok(String::new())
            },
            "TAB1",
        )
        .unwrap();
        assert_eq!(
            *asked.borrow(),
            "-s TAB1 shell am start -n com.projectgraphite.slate/.MainActivity"
        );
    }

    #[test]
    fn only_tablets_on_a_cable_are_listed() {
        let found = cabled(LISTING);
        assert_eq!(
            found
                .iter()
                .map(|tablet| tablet.serial.as_str())
                .collect::<Vec<_>>(),
            ["TAB1", "PHONE"]
        );
        assert_eq!(found[0].model, "Tab One");
    }

    #[test]
    fn the_rule_is_set_once_on_the_chosen_tablet_alone_and_removed() {
        let fake = Fake::new();
        let adb = |arguments: &[&str]| fake.answer(arguments);
        link(&adb, "TAB1").unwrap();
        link(&adb, "TAB1").unwrap();
        unlink(&adb, "TAB1").unwrap();
        let asked = fake.asked.borrow();
        let set = format!("-s TAB1 reverse tcp:{PORT} tcp:{PORT}");
        assert_eq!(asked.iter().filter(|line| **line == set).count(), 1);
        assert!(
            asked
                .iter()
                .all(|line| line == "devices -l" || line.starts_with("-s TAB1 "))
        );
        assert!(
            asked
                .iter()
                .all(|line| !line.contains("kill-server") && !line.contains("--remove-all"))
        );
        assert!(fake.rules.borrow().is_empty());
    }

    #[test]
    fn nothing_is_done_without_a_chosen_and_allowed_tablet() {
        let fake = Fake::new();
        let adb = |arguments: &[&str]| fake.answer(arguments);
        assert!(link(&adb, "").is_err());
        assert!(link(&adb, "GONE").is_err());
        assert_eq!(
            link(&adb, "PHONE").unwrap_err(),
            "Allow USB debugging on the device"
        );
        assert!(install(&adb, "TAB1", Path::new("no such file")).is_err());
        assert!(fake.asked.borrow().iter().all(|line| line == "devices -l"));
        install(&adb, "TAB1", &env::current_exe().unwrap()).unwrap();
    }

    #[test]
    fn wireless_debugging_is_paired_and_connected_on_the_local_network_only() {
        let told = RefCell::new(Vec::new());
        let paired = pair(
            |arguments, code| {
                told.borrow_mut()
                    .push((arguments.join(" "), code.to_owned()));
                Ok("Successfully paired to 192.168.1.5:41000".into())
            },
            "192.168.1.5:41000",
            "123456",
        );
        assert!(paired.is_ok());
        assert_eq!(
            *told.borrow(),
            [("pair 192.168.1.5:41000".to_owned(), "123456".to_owned())]
        );
        assert!(pair(|_, _| panic!("asked"), "8.8.8.8:5555", "123456").is_err());
        assert!(pair(|_, _| panic!("asked"), "192.168.1.5:41000", "12ab").is_err());
        let failed = |_: &[&str]| Ok("failed to connect to 192.168.1.5:1".to_owned());
        assert!(connect(&failed, "192.168.1.5:1").is_err());
    }

    #[test]
    fn adb_is_taken_from_the_given_folder_or_the_sdk() {
        let root = env::temp_dir().join(format!("slate-adb-{}", std::process::id()));
        let tools = root.join(r"Android\Sdk\platform-tools");
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::write(tools.join("adb.exe"), "").unwrap();
        let at = |name: &str| (name == "LOCALAPPDATA").then(|| root.display().to_string());
        assert_eq!(locate("", at), Some(tools.join("adb.exe")));
        assert_eq!(
            locate(&tools.display().to_string(), |_| None),
            Some(tools.join("adb.exe"))
        );
        assert_eq!(locate(r"C:\no\such\folder", at), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_device_is_used_when_slate_is_on_it_and_debugging_is_allowed() {
        let tablets = cabled(LISTING);
        let with = Fake::new();
        let there = |arguments: &[&str]| match arguments {
            ["-s", "TAB1", "shell", "pm", "path", APP] => Ok("package:/data/app/base.apk".into()),
            _ => with.answer(arguments),
        };
        assert_eq!(settle(&there, &tablets[0]), Outcome::Linked);
        assert!(with.rules.borrow().contains(&rule()));
        assert_eq!(settle(&there, &tablets[1]), Outcome::Waiting);
        let without = Fake::new();
        let missing = |arguments: &[&str]| without.answer(arguments);
        assert_eq!(settle(&missing, &tablets[0]), Outcome::Missing);
        assert!(without.rules.borrow().is_empty());
    }

    #[test]
    fn ignored_devices_and_emulators_are_left_alone() {
        let serials = |usb: &Usb| {
            wanted(LISTING, usb)
                .into_iter()
                .map(|tablet| tablet.serial)
                .collect::<Vec<_>>()
        };
        let mut usb = Usb::default();
        assert_eq!(serials(&usb), ["TAB1", "PHONE"]);
        usb.ignored.push("PHONE".to_owned());
        usb.serial = "192.168.1.5:5555".to_owned();
        assert_eq!(serials(&usb), ["TAB1", "192.168.1.5:5555"]);
    }

    #[test]
    fn a_device_plugged_in_again_is_a_new_visit() {
        let again = LISTING.replace("transport_id:1", "transport_id:9");
        assert!(cabled(LISTING)[0] != cabled(&again)[0]);
        assert!(cabled(LISTING)[1] == cabled(&again)[1]);
    }

    #[test]
    fn what_adb_announces_is_read_by_its_length() {
        let mut said = &b"0005TAB1\n0000"[..];
        assert_eq!(told(&mut said).unwrap(), "List of devices\nTAB1\n");
        assert_eq!(told(&mut said).unwrap(), "List of devices\n");
        assert!(told(&mut said).is_err());
    }
}
