mod bambu;
mod klipper;
mod octoprint;

use super::web::{self, Address};
use crate::apps::base64;
use crate::config::Config;
use crate::hub::Hub;
use crate::services::{Account, Ask, Field, Service};
use crate::wait::until;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const TOPIC: &str = "printers";
const POLL: Duration = Duration::from_secs(5);
const READ_BACK: Duration = Duration::from_secs(8);
const LARGEST_PICTURE: usize = 6 * 1024 * 1024;

pub static SERVICE: Service = Service {
    id: "printer",
    name: "3D printer",
    about: "Klipper through Moonraker, Bambu Lab on your network, or OctoPrint",
    group: "Home",
    help: "Bambu Lab: the access code and serial number are on the printer's screen, under network settings. OctoPrint: an application key. Moonraker: the API key only if it asks for one",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "the name",
            ask: Ask::Text("Workshop"),
            needed: true,
        },
        Field {
            key: "kind",
            title: "Kind",
            ask: Ask::Pick(kinds),
            needed: true,
        },
        Field {
            key: "address",
            title: "the address",
            ask: Ask::Text("192.168.1.40, with a port if it is not the usual one"),
            needed: true,
        },
        Field {
            key: "key",
            title: "the access code or API key",
            ask: Ask::Secret(""),
            needed: false,
        },
        Field {
            key: "serial",
            title: "the serial number",
            ask: Ask::Text("Bambu Lab only"),
            needed: false,
        },
        Field {
            key: "camera",
            title: "a camera picture address",
            ask: Ask::Text("Only if the printer's own camera is not found"),
            needed: false,
        },
    ],
    topics: &[TOPIC],
    check: |account| {
        let report = Printer::of(account)?.session()?.status()?;
        Ok(format!(
            "{} answered and is {}",
            account.text("name"),
            report.status
        ))
    },
};

fn kinds() -> Vec<(String, String)> {
    [
        ("klipper", "Klipper (Moonraker)"),
        ("bambu", "Bambu Lab"),
        ("octoprint", "OctoPrint"),
    ]
    .map(|(value, name)| (value.to_owned(), name.to_owned()))
    .into()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Heat {
    pub id: String,
    pub name: String,
    pub temp: f64,
    pub target: Option<f64>,
    pub set: bool,
    pub colour: Option<String>,
    pub material: Option<String>,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Filament {
    pub colour: Option<String>,
    pub material: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Report {
    pub status: String,
    pub progress: Option<u8>,
    pub left: Option<u64>,
    pub at: u64,
    pub layer: Option<u32>,
    pub layers: Option<u32>,
    pub file: Option<String>,
    pub message: Option<String>,
    pub heats: Vec<Heat>,
    pub filaments: Vec<Filament>,
    pub light: Option<bool>,
    pub speed: Option<u32>,
    #[serde(skip)]
    pub stream: Option<String>,
}

impl Report {
    pub fn busy(&self) -> bool {
        matches!(self.status.as_str(), "printing" | "paused" | "preparing")
    }
}

pub fn degrees(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|number| number.is_finite())
        .map(|number| (number * 10.0).round() / 10.0)
}

pub fn file_name(path: &str) -> Option<String> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let name = [".gcode", ".3mf"]
        .iter()
        .find_map(|ending| name.strip_suffix(ending))
        .unwrap_or(name);
    (!name.is_empty()).then(|| name.chars().take(120).collect())
}

pub fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Pause,
    Resume,
    Stop,
    Light(bool),
    Speed(u32),
    Heat(String, f64),
    Home,
    Start(String),
}

fn guard(report: &Report, command: &Command, held: bool) -> Result<(), String> {
    let status = report.status.as_str();
    let hold = |why: &str| {
        if held {
            Ok(())
        } else {
            Err(format!("Hold to {why}"))
        }
    };
    let only = |fits: bool, why: &str| if fits { Ok(()) } else { Err(why.to_owned()) };
    match command {
        Command::Pause => only(status == "printing", "Nothing is printing"),
        Command::Resume => {
            only(status == "paused", "The print is not paused")?;
            hold("resume")
        }
        Command::Stop => {
            only(report.busy(), "Nothing is printing")?;
            hold("stop the print")
        }
        Command::Home => {
            only(!report.busy(), "The printer is busy")?;
            hold("home the axes")
        }
        Command::Start(_) => {
            only(!report.busy() && status != "offline", "The printer is busy")?;
            hold("start the print")
        }
        Command::Heat(id, value) => {
            let limit = match id.as_str() {
                "bed" | "heater_bed" => 130.0,
                id if id.contains("chamber") => 80.0,
                _ => 350.0,
            };
            only(
                (0.0..=limit).contains(value),
                "That temperature is out of range",
            )?;
            only(
                report.heats.iter().any(|heat| heat.id == *id && heat.set),
                "That heater cannot be set",
            )?;
            if *value > 0.0 { hold("heat") } else { Ok(()) }
        }
        Command::Speed(_) => only(report.status != "offline", "The printer is not connected"),
        Command::Light(_) => only(
            report.light.is_some(),
            "This printer has no light to switch",
        ),
    }
}

fn reflects(report: &Report, command: &Command) -> bool {
    match command {
        Command::Pause => report.status == "paused",
        Command::Resume => matches!(report.status.as_str(), "printing" | "preparing"),
        Command::Stop => !report.busy(),
        Command::Light(on) => report.light == Some(*on),
        Command::Speed(speed) => report.speed.is_none_or(|now| now == *speed),
        Command::Heat(id, value) => report
            .heats
            .iter()
            .any(|heat| heat.id == *id && heat.target.unwrap_or_default() == value.round()),
        Command::Home => true,
        Command::Start(_) => report.busy(),
    }
}

fn said(name: &str, command: &Command) -> String {
    match command {
        Command::Pause => format!("{name} is paused"),
        Command::Resume => format!("{name} is printing again"),
        Command::Stop => format!("{name} stopped the print"),
        Command::Light(on) => format!("The light of {name} is {}", if *on { "on" } else { "off" }),
        Command::Speed(_) => format!("{name} took the new speed"),
        Command::Heat(_, value) if *value > 0.0 => format!("{name} is heating to {value}°"),
        Command::Heat(..) => format!("That heater of {name} is off"),
        Command::Home => format!("{name} is homing"),
        Command::Start(file) => {
            format!("{name} is printing {}", file_name(file).unwrap_or_default())
        }
    }
}

pub struct Printer {
    account: Account,
    pub address: Address,
    pub key: Option<String>,
}

impl Printer {
    fn of(account: &Account) -> Result<Self, String> {
        let port = match account.text("kind") {
            "klipper" => 7125,
            "bambu" => 8883,
            _ => 80,
        };
        let address = Address::parse(account.text("address"), port)?;
        if !address.secure {
            web::local_only(&address)?;
        }
        Ok(Self {
            account: account.clone(),
            address,
            key: account.secret("key"),
        })
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    pub fn http(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(u16, Vec<u8>), String> {
        let headers = self
            .key
            .as_deref()
            .map(|key| ("X-Api-Key", key))
            .into_iter()
            .collect::<Vec<_>>();
        let (status, answer) = web::ask(
            &self.account,
            &self.address,
            method,
            path,
            &headers,
            body,
            web::PATIENCE,
        )?;
        match status {
            401 | 403 => Err("The printer refused the API key".to_owned()),
            _ => Ok((status, answer)),
        }
    }

    fn session(self) -> Result<Session, String> {
        Ok(match self.account.text("kind") {
            "klipper" => Session::Klipper(klipper::Klipper::new(self)),
            "octoprint" => Session::Octo(self),
            "bambu" => Session::Bambu(Box::new(bambu::Bambu::connect(self)?)),
            _ => return Err("Choose what kind of printer it is".to_owned()),
        })
    }
}

enum Session {
    Klipper(klipper::Klipper),
    Octo(Printer),
    Bambu(Box<bambu::Bambu>),
}

impl Session {
    fn status(&mut self) -> Result<Report, String> {
        match self {
            Self::Klipper(klipper) => klipper.status(),
            Self::Octo(printer) => octoprint::status(printer),
            Self::Bambu(bambu) => bambu.status(),
        }
    }

    fn command(&mut self, command: &Command) -> Result<(), String> {
        match self {
            Self::Klipper(klipper) => klipper.command(command),
            Self::Octo(printer) => octoprint::command(printer, command),
            Self::Bambu(bambu) => bambu.command(command),
        }
    }

    fn files(&mut self) -> Result<Vec<String>, String> {
        match self {
            Self::Klipper(klipper) => klipper.files(),
            Self::Octo(printer) => octoprint::files(printer),
            Self::Bambu(_) => Err("Start stored files from the printer or Bambu Studio".to_owned()),
        }
    }
}

struct Live {
    signature: String,
    link: &'static str,
    why: String,
    report: Report,
}

pub struct Printers {
    config: Arc<Config>,
    live: Mutex<HashMap<String, Live>>,
}

fn signature(account: &Account) -> String {
    ["name", "kind", "address", "serial", "camera"]
        .map(|key| account.text(key))
        .join("\n")
        + &account.secret("key").unwrap_or_default()
}

impl Printers {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            live: Mutex::default(),
        }
    }

    fn account(&self, id: &str) -> Result<Account, String> {
        self.config
            .accounts(SERVICE.id)
            .into_iter()
            .find(|account| account.id == id)
            .ok_or_else(|| "That printer is no longer set up on the PC".to_owned())
    }

    pub fn run(self: Arc<Self>, hub: Arc<Hub>) {
        loop {
            hub.wait_watched(TOPIC);
            let accounts = self.config.accounts(SERVICE.id);
            for account in &accounts {
                let signature = signature(account);
                let mut live = self.live.lock().unwrap();
                if live
                    .get(&account.id)
                    .is_some_and(|known| known.signature == signature)
                {
                    continue;
                }
                live.insert(
                    account.id.clone(),
                    Live {
                        signature: signature.clone(),
                        link: "connecting",
                        why: String::new(),
                        report: Report::default(),
                    },
                );
                drop(live);
                let (printers, hub, account) = (self.clone(), hub.clone(), account.clone());
                thread::spawn(move || printers.follow(&hub, &account, &signature));
            }
            hub.publish(TOPIC, &self.picture_of(&accounts));
            hub.rest(TOPIC, Duration::from_secs(1));
        }
    }

    fn picture_of(&self, accounts: &[Account]) -> Value {
        let live = self.live.lock().unwrap();
        let printers = accounts
            .iter()
            .filter_map(|account| {
                let known = live.get(&account.id)?;
                let mut printer = serde_json::to_value(&known.report).ok()?;
                printer["id"] = account.id.as_str().into();
                printer["name"] = account.text("name").into();
                printer["maker"] = account.text("kind").into();
                printer["link"] = known.link.into();
                printer["why"] = known.why.as_str().into();
                Some(printer)
            })
            .collect::<Vec<_>>();
        json!({"printers": printers})
    }

    fn keep(
        &self,
        id: &str,
        signature: &str,
        link: &'static str,
        why: String,
        report: Option<Report>,
    ) {
        if let Some(live) = self.live.lock().unwrap().get_mut(id)
            && live.signature == signature
        {
            live.link = link;
            live.why = why;
            if let Some(report) = report {
                live.report = report;
            }
        }
    }

    fn follow(&self, hub: &Hub, account: &Account, signature: &str) {
        let current = || {
            self.live
                .lock()
                .unwrap()
                .get(&account.id)
                .is_some_and(|live| live.signature == signature)
                && self.account(&account.id).is_ok()
        };
        let mut wait = POLL;
        while hub.watched(TOPIC) && current() {
            let failed = Printer::of(account)
                .and_then(Printer::session)
                .and_then(|mut session| {
                    while hub.watched(TOPIC) && current() {
                        let report = session.status()?;
                        self.keep(&account.id, signature, "ok", String::new(), Some(report));
                        wait = POLL;
                        if !matches!(session, Session::Bambu(_)) {
                            hub.wait_for(TOPIC, POLL, |watched| !watched);
                        }
                    }
                    Ok(())
                });
            if let Err(why) = failed {
                self.keep(&account.id, signature, "error", why, None);
                hub.wait_for(TOPIC, wait, |watched| !watched);
                wait = (wait * 2).min(Duration::from_secs(60));
            }
        }
        let mut live = self.live.lock().unwrap();
        if live
            .get(&account.id)
            .is_some_and(|known| known.signature == signature)
        {
            live.remove(&account.id);
        }
    }

    fn control(
        &self,
        account: &Account,
        command: Option<Command>,
        message: &Value,
    ) -> Result<String, String> {
        let name = account.text("name");
        let mut session = Printer::of(account)?.session()?;
        let before = session.status()?;
        let command = match command {
            Some(command) => command,
            None => match message["act"].as_str().unwrap_or_default() {
                "printer.light" => Command::Light(
                    message["on"]
                        .as_bool()
                        .unwrap_or(before.light != Some(true)),
                ),
                _ if before.status == "paused" => Command::Resume,
                _ => Command::Pause,
            },
        };
        guard(&before, &command, message["held"] == true)?;
        session.command(&command)?;
        let mut after = before;
        let mut failed = None;
        let done = until(READ_BACK, || match session.status() {
            Ok(report) => {
                after = report;
                reflects(&after, &command)
            }
            Err(error) => {
                failed = Some(error);
                true
            }
        });
        if let Some(error) = failed {
            return Err(error);
        }
        self.keep(
            &account.id,
            &signature(account),
            "ok",
            String::new(),
            Some(after),
        );
        if done {
            Ok(said(name, &command))
        } else if account.text("kind") == "bambu" {
            Err(format!(
                "{name} did not change. Newer firmware needs LAN only mode and developer mode for this"
            ))
        } else {
            Err(format!("{name} did not change"))
        }
    }

    fn picture(&self, account: &Account) -> Result<Value, String> {
        let stream = self
            .live
            .lock()
            .unwrap()
            .get(&account.id)
            .and_then(|live| live.report.stream.clone());
        let printer = Printer::of(account)?;
        let picture = match account.text("camera") {
            "" => match account.text("kind") {
                "klipper" => klipper::picture(&printer)?,
                "octoprint" => fetch(
                    &printer,
                    &format!("{}/webcam/?action=snapshot", printer.address.url()),
                )?,
                _ => bambu::picture(&printer, stream.as_deref())?,
            },
            given => fetch(&printer, given)?,
        };
        if !picture.starts_with(&[0xff, 0xd8]) || picture.len() > LARGEST_PICTURE {
            return Err("The camera did not give a picture".to_owned());
        }
        Ok(base64(&picture).into())
    }

    pub fn answer(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        if action == "printer.list" {
            return Ok(self
                .config
                .accounts(SERVICE.id)
                .iter()
                .map(|account| json!({"id": account.id, "name": account.text("name"), "maker": account.text("kind")}))
                .collect());
        }
        let account = self.account(message["id"].as_str().unwrap_or_default())?;
        let number = || message["value"].as_f64().ok_or("A number is needed");
        let command = match action {
            "printer.picture" => return self.picture(&account),
            "printer.files" => {
                return Ok(Printer::of(&account)?.session()?.files()?.into());
            }
            "printer.pause" => Some(Command::Pause),
            "printer.resume" => Some(Command::Resume),
            "printer.stop" => Some(Command::Stop),
            "printer.home" => Some(Command::Home),
            "printer.toggle" | "printer.light" => None,
            "printer.speed" => Some(Command::Speed(number()?.clamp(1.0, 300.0) as u32)),
            "printer.heat" => Some(Command::Heat(
                message["heat"].as_str().unwrap_or_default().to_owned(),
                number()?.round(),
            )),
            "printer.start" => Some(Command::Start(
                message["file"]
                    .as_str()
                    .filter(|file| !file.is_empty() && !file.contains(".."))
                    .ok_or("Choose a file")?
                    .to_owned(),
            )),
            other => return Err(format!("unknown action {other}")),
        };
        self.control(&account, command, message).map(Value::from)
    }
}

pub fn fetch(printer: &Printer, url: &str) -> Result<Vec<u8>, String> {
    let address = Address::parse(url, 80)?;
    let path = if address.base.is_empty() { "/" } else { "" };
    let same = address.host == printer.address.host;
    if !address.secure {
        web::local_only(&address)?;
    }
    let headers = printer
        .key
        .as_deref()
        .filter(|_| same)
        .map(|key| ("X-Api-Key", key))
        .into_iter()
        .collect::<Vec<_>>();
    match web::ask(
        printer.account(),
        &address,
        "GET",
        path,
        &headers,
        None,
        web::PATIENCE,
    )? {
        (200, picture) => Ok(picture),
        (status, _) => Err(format!("The camera answered {status}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(status: &str) -> Report {
        Report {
            status: status.to_owned(),
            heats: vec![Heat {
                id: "extruder".to_owned(),
                set: true,
                ..Heat::default()
            }],
            ..Report::default()
        }
    }

    #[test]
    fn anything_that_could_hurt_needs_a_hold_and_the_right_moment() {
        let paused = report("paused");
        let printing = report("printing");
        let idle = report("idle");
        for (on, command) in [
            (&paused, Command::Resume),
            (&printing, Command::Stop),
            (&idle, Command::Home),
            (&idle, Command::Start("a.gcode".to_owned())),
            (&idle, Command::Heat("extruder".to_owned(), 200.0)),
        ] {
            assert!(guard(on, &command, false).is_err(), "{command:?}");
            assert!(guard(on, &command, true).is_ok(), "{command:?}");
        }
        assert!(guard(&printing, &Command::Home, true).is_err());
        assert!(guard(&idle, &Command::Pause, true).is_err());
        assert!(guard(&idle, &Command::Heat("extruder".to_owned(), 900.0), true).is_err());
        assert!(guard(&idle, &Command::Heat("fan".to_owned(), 0.0), true).is_err());
        assert!(guard(&idle, &Command::Heat("extruder".to_owned(), 0.0), false).is_ok());
        assert!(guard(&idle, &Command::Light(true), false).is_err());
    }

    #[test]
    fn names_and_paths_are_cleaned_for_reading_and_sending() {
        assert_eq!(file_name("jobs/Part one.gcode").unwrap(), "Part one");
        assert_eq!(file_name(""), None);
        assert_eq!(encoded("a b/c&d.gcode"), "a%20b/c%26d.gcode");
    }
}
