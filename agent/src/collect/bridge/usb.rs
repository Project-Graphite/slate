use crate::actions::CREATE_NO_WINDOW;
use crate::config::{Config, Usb};
use crate::icons;
use crate::mods::{DEVICES, Mod, usb_health};
use crate::registry::Registry;
use crate::server::PORT;
use crate::wait::until;
use serde_json::{Value, json};
use std::env;
use std::io::{Read, Write};
use std::net::SocketAddrV4;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(10);
const PACKAGE: &str = "Slate.apk";
pub const CONNECTED: &str = "Connected through adb";

static USB: Mod = Mod::new(
    DEVICES,
    "usb",
    "USB cable",
    "Connects a device by cable, without Wi-Fi",
    icons::LINK,
    &[],
    &[],
)
.checked(usb_health);

type Adb<'a> = dyn Fn(&[&str]) -> Result<String, String> + 'a;

struct State {
    status: String,
    found: Vec<Value>,
    changes: u64,
}

static STATE: Mutex<State> = Mutex::new(State {
    status: String::new(),
    found: Vec::new(),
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
            "Give the address and port the device shows, for example 192.168.1.5:41234".to_owned()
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
        "adb was not found. Install Android platform-tools or give its folder".to_owned()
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

struct Tablet {
    serial: String,
    state: String,
    model: String,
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
            let model = parts
                .find_map(|part| part.strip_prefix("model:"))
                .unwrap_or_default()
                .replace('_', " ");
            Some(Tablet {
                serial,
                state,
                model,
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
        return Err("Choose which device first".to_owned());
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
            return Err("adb did not keep the connection".to_owned());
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
        return Err(format!("{PACKAGE} is not beside Slate.exe"));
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
        "com.projectgraphite.slate/.MainActivity",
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

fn keep(config: &Config) -> ! {
    let mut linked = None::<(PathBuf, String)>;
    loop {
        let changes = STATE.lock().unwrap().changes;
        let usb = config.read(|settings| settings.usb.clone());
        if let Some((path, serial)) = &linked
            && (!usb.on || *serial != usb.serial)
        {
            let adb = |arguments: &[&str]| run(path, arguments, EVERY);
            if let Err(why) = unlink(&adb, serial) {
                crate::log::write(&format!("usb: {why}"));
            }
            linked = None;
        }
        let status = if !usb.on {
            String::new()
        } else {
            let done = started(config).and_then(|path| {
                if wireless(&usb.serial).is_ok() {
                    connect(
                        &|arguments: &[&str]| run(&path, arguments, EVERY),
                        &usb.serial,
                    )?;
                }
                link(
                    &|arguments: &[&str]| run(&path, arguments, EVERY),
                    &usb.serial,
                )?;
                if usb.open && linked.is_none() {
                    open(
                        &|arguments: &[&str]| run(&path, arguments, EVERY),
                        &usb.serial,
                    )?;
                }
                linked = Some((path, usb.serial.clone()));
                Ok(())
            });
            if done.is_err() {
                linked = None;
            }
            done.map_or_else(|why| why, |()| CONNECTED.to_owned())
        };
        STATE.lock().unwrap().status = status;
        pause(changes, usb.on.then_some(EVERY));
    }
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
    let state = STATE.lock().unwrap();
    let found = state
        .found
        .iter()
        .filter(|found| !ignored.iter().any(|serial| found["serial"] == **serial))
        .collect::<Vec<_>>();
    json!({"on": on, "adb": adb, "serial": serial, "ignored": ignored, "open": open, "status": state.status, "found": found})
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
        "usb.choose" => {
            let serial = body["serial"].as_str().unwrap_or_default().to_owned();
            save(&|usb| usb.serial.clone_from(&serial))?;
            Ok("Chosen".to_owned())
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
        "usb.find" => {
            let path = started(config)?;
            let found = cabled(&run(&path, &["devices", "-l"], EVERY)?)
                .iter()
                .map(|tablet| json!({"serial": tablet.serial, "model": tablet.model, "state": tablet.state}))
                .collect::<Vec<_>>();
            let said = if found.is_empty() {
                "No device is connected by USB. Turn on USB debugging on it".to_owned()
            } else {
                format!("Found {}", found.len())
            };
            STATE.lock().unwrap().found = found;
            Ok(said)
        }
        "usb.pair" => {
            let path = started(config)?;
            pair(
                |arguments, code| fed(&path, arguments, code, EVERY),
                body["address"].as_str().unwrap_or_default(),
                body["code"].as_str().unwrap_or_default().trim(),
            )?;
            Ok(
                "Paired. Now connect with the address on the first Wireless debugging screen"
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
            Ok("Connected without a cable".to_owned())
        }
        "usb.install" => {
            let path = started(config)?;
            let program = env::current_exe().map_err(|error| error.to_string())?;
            install(
                &|arguments: &[&str]| run(&path, arguments, Duration::from_secs(180)),
                &config.read(|settings| settings.usb.serial.clone()),
                &program.with_file_name(PACKAGE),
            )?;
            Ok("Slate is installed on the device".to_owned())
        }
        other => Err(format!("unknown USB request {other}")),
    }
}

pub fn register(registry: &mut Registry) {
    let config: Arc<Config> = registry.config.clone();
    registry.always("usb", move |_| keep(&config));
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
}
