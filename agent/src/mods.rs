use crate::actions::Actions;
use crate::collect::assistants::approvals;
use crate::collect::bridge::usb;
use crate::collect::personal::Personal;
use crate::collect::sensors::abilities;
use crate::collect::{calendar, discord, processes, routines, shadowplay};
use crate::config::Config;
use crate::hub::Hub;
use crate::icons;
use crate::local::{App, BEACON, LATTICE};
use crate::services::Services;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub enum Health {
    Ready(String),
    Setup(String),
    Absent(String),
    Trouble(String),
}

impl Health {
    pub fn of(done: Result<String, String>) -> Self {
        match done {
            Ok(said) => Self::Ready(said),
            Err(why) => Self::Trouble(why),
        }
    }

    fn shown(&self) -> (&'static str, &str) {
        match self {
            Self::Ready(words) => ("ready", words),
            Self::Setup(words) => ("setup", words),
            Self::Absent(words) => ("absent", words),
            Self::Trouble(words) => ("trouble", words),
        }
    }
}

pub type Check = fn(&Actions) -> Health;
pub type Switched = Box<dyn Fn(bool) + Send + Sync>;

pub struct Mod {
    pub group: &'static str,
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub icon: &'static str,
    pub topics: &'static [&'static str],
    pub actions: &'static [&'static str],
    pub services: &'static [&'static str],
    needed: usize,
    check: Option<Check>,
    personal: Option<&'static Personal>,
    off_at_first: bool,
    get: &'static str,
}

impl Mod {
    pub const fn new(
        group: &'static str,
        id: &'static str,
        name: &'static str,
        about: &'static str,
        icon: &'static str,
        topics: &'static [&'static str],
        actions: &'static [&'static str],
    ) -> Self {
        Self {
            group,
            id,
            name,
            about,
            icon,
            topics,
            actions,
            services: &[],
            needed: 0,
            check: None,
            personal: None,
            off_at_first: false,
            get: "",
        }
    }

    pub const fn services(mut self, services: &'static [&'static str]) -> Self {
        self.services = services;
        self
    }

    pub const fn needing(mut self, first: usize) -> Self {
        self.needed = first;
        self
    }

    pub const fn checked(mut self, check: Check) -> Self {
        self.check = Some(check);
        self
    }

    pub const fn personal(mut self, one: &'static Personal) -> Self {
        self.personal = Some(one);
        self
    }

    pub const fn off_at_first(mut self) -> Self {
        self.off_at_first = true;
        self
    }

    pub const fn from(mut self, link: &'static str) -> Self {
        self.get = link;
        self
    }

    fn look(&self, actions: &Actions) -> Option<Health> {
        self.personal
            .map(Personal::health)
            .or_else(|| Some(self.check?(actions)))
    }
}

pub const TIME: &str = "Time and weather";
pub const PC: &str = "The PC";
pub const CONTROL: &str = "Control the PC";
pub const SOUND: &str = "Sound and media";
pub const WORK: &str = "Work and people";
pub const HOME: &str = "Home";
pub const WEB: &str = "From the web";
pub const DEVICES: &str = "Your devices";
pub const PERSONAL: &str = "Personal mods";

pub static BUILT_IN: [Mod; 30] = [
    Mod::new(
        TIME,
        "weather",
        "Weather",
        "Now, the next hours and the next days",
        icons::CLOUD,
        &["weather"],
        &["place"],
    )
    .checked(weather),
    Mod::new(
        TIME,
        "calendar",
        "Calendar",
        "The month, the agenda and reminders, with your calendar links",
        icons::CALENDAR,
        &["calendar"],
        &["agenda", "calendar"],
    )
    .services(&["calendars"]),
    Mod::new(
        TIME,
        "strata",
        "Strata",
        "Events and tasks from Strata, and notes and habits kept there",
        icons::CALENDAR,
        &["calendar"],
        &["strata", "agenda", "calendar"],
    )
    .services(&["strata"])
    .needing(1)
    .from(calendar::SERVICE.page)
    .off_at_first(),
    Mod::new(
        PC,
        "readings",
        "Readings",
        "Processor, graphics, memory, disks and network, as numbers and graphs",
        icons::THERMOMETER,
        &[
            "stats", "sensors", "cores", "graphics", "memory", "adapters", "health", "drives",
            "machine",
        ],
        &["disk"],
    )
    .services(&["librehardwaremonitor"]),
    Mod::new(
        PC,
        "processes",
        "Processes",
        "What uses the PC, with a way to end it",
        icons::SLIDERS,
        &["processes"],
        &["process"],
    ),
    Mod::new(
        PC,
        "batteries",
        "Batteries",
        "The charge of every wireless device",
        icons::BATTERY,
        &["batteries"],
        &["batteries"],
    ),
    Mod::new(
        PC,
        "startup",
        "Startup apps",
        "What starts with Windows",
        icons::BOLT,
        &["startup"],
        &["startup"],
    ),
    Mod::new(
        PC,
        "monitors",
        "Monitors",
        "Brightness, contrast and input of each screen",
        icons::MONITOR,
        &["monitors"],
        &["monitor"],
    ),
    Mod::new(
        PC,
        "network",
        "Network tools",
        "Connection, ping and waking a device",
        icons::WIFI,
        &["network"],
        &["network"],
    ),
    Mod::new(
        PC,
        "privacy",
        "Microphone and camera",
        "Which app is listening or watching",
        icons::MIC,
        &["privacy"],
        &["privacy"],
    ),
    Mod::new(
        PC,
        "games",
        "Games",
        "Your games, ready to launch",
        icons::GAME,
        &["games"],
        &["game"],
    )
    .services(&["games"]),
    Mod::new(
        CONTROL,
        "input",
        "Trackpad and keyboard",
        "Moving the pointer, typing and hotkeys from a device",
        icons::CURSOR,
        &[],
        &["input", "keys"],
    ),
    Mod::new(
        CONTROL,
        "open",
        "Open apps and links",
        "Keys that open an app or a page on the PC",
        icons::SEND,
        &[],
        &["open", "link"],
    ),
    Mod::new(
        CONTROL,
        "power",
        "Power and lock",
        "Lock, displays off, sleep, restart and shut down, and resting the screens of your devices",
        icons::POWER,
        &["power"],
        &["power", "system", "devices"],
    ),
    Mod::new(
        CONTROL,
        "windows",
        "Open windows",
        "What is open on the PC, and where",
        icons::WINDOWS,
        &["windows"],
        &["window"],
    ),
    Mod::new(
        CONTROL,
        "clipboard",
        "Clipboard",
        "What the PC copied, and saved snippets",
        icons::CLIPBOARD,
        &["clipboard"],
        &["clip"],
    ),
    Mod::new(
        CONTROL,
        "front",
        "Pages that follow the PC",
        "A device turns to a page when an app comes to the front",
        icons::DASHBOARD,
        &["front"],
        &["front"],
    ),
    Mod::new(
        SOUND,
        "media",
        "Now playing",
        "What plays on the PC, with its controls and a sleep timer",
        icons::PLAY,
        &["media", "art", "sleeptimer"],
        &["media", "sleeptimer"],
    ),
    Mod::new(
        SOUND,
        "spotify",
        "Spotify",
        "Likes, playlists, the queue and Spotify's own volume",
        icons::MUSIC,
        &["spotify"],
        &["spotify"],
    )
    .services(&["spotify"]),
    Mod::new(
        SOUND,
        "lyrics",
        "Lyrics",
        "Words of the song, looked up at lrclib.net",
        icons::LYRICS,
        &["lyrics"],
        &[],
    ),
    Mod::new(
        SOUND,
        "audio",
        "Windows mixer",
        "The volume of every app and device",
        icons::MIXER,
        &["audio", "peaks"],
        &["audio"],
    ),
    Mod::new(
        SOUND,
        "sonar",
        "SteelSeries Sonar",
        "Channels, devices, presets and the equaliser",
        icons::HEADPHONES,
        &["sonar"],
        &["sonar"],
    )
    .checked(sonar),
    Mod::new(
        SOUND,
        "capture",
        "Recording",
        "Recording, clips and screenshots",
        icons::RECORD,
        &["capture"],
        &["capture"],
    )
    .checked(capture),
    Mod::new(
        WORK,
        "agents",
        "Coding agents",
        "Sessions Slate reads from each agent's own files",
        icons::SPARKLE,
        &["agents", "sessions"],
        &["sessions"],
    )
    .services(&["agent-sessions"]),
    Mod::new(
        WORK,
        "lattice",
        "Lattice",
        "Stored sessions, tokens and limits from Lattice, and starting a session in it",
        icons::SPARKLE,
        &["lattice", "agents"],
        &["lattice"],
    )
    .checked(lattice)
    .from("https://github.com/Project-Graphite/lattice/releases/latest")
    .off_at_first(),
    Mod::new(
        WORK,
        "beacon",
        "Beacon",
        "Live session states, requests and prompts from Beacon",
        icons::BELL,
        &["agents"],
        &["agents"],
    )
    .checked(beacon)
    .from("https://github.com/Project-Graphite/beacon/releases/latest")
    .off_at_first(),
    Mod::new(
        WORK,
        "quotas",
        "Plan limits",
        "How much of each plan is used",
        icons::CLOCK,
        &["quotas"],
        &["quotas"],
    )
    .services(&["limits", "limit-sources"]),
    Mod::new(
        WORK,
        "discord",
        "Discord",
        "Your call, voice settings and channels to join",
        icons::MESSAGE,
        &["discord", "discordlist"],
        &["discord", "talk", "browse", "avatar"],
    )
    .checked(voice),
    Mod::new(
        WORK,
        "docker",
        "Docker",
        "Containers by project, with start and stop",
        icons::DOCKER,
        &["docker", "dockerstats"],
        &["docker"],
    )
    .checked(docker),
    Mod::new(
        WORK,
        "github",
        "GitHub",
        "Reviews, pull requests, checks and notifications",
        icons::PULL,
        &["github"],
        &["github"],
    )
    .checked(github),
];

fn weather(actions: &Actions) -> Health {
    match actions.config().read(|settings| {
        settings
            .weather
            .as_ref()
            .map(|place| format!("Shows {}", place.name))
    }) {
        Some(shows) => Health::Ready(shows),
        None => Health::Setup("No place chosen".to_owned()),
    }
}

fn sonar(actions: &Actions) -> Health {
    if !abilities::under("ProgramData", r"SteelSeries\GG\apps\sonar") {
        return Health::Absent("SteelSeries GG is not installed on this PC".to_owned());
    }
    Health::of(actions.sonar.address().map(|_| "Connected".to_owned()))
}

fn capture(actions: &Actions) -> Health {
    if shadowplay::installed() {
        Health::of(
            actions
                .shadowplay
                .status(Duration::from_secs(1))
                .map(|_| "Connected to the NVIDIA app".to_owned()),
        )
    } else {
        Health::Ready("Uses Xbox Game Bar".to_owned())
    }
}

pub fn standing(name: &str, reached: io::Result<()>, installed: bool) -> Health {
    match reached {
        Ok(()) => Health::Ready(format!("{name} is running")),
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Health::Trouble(format!("{name} did not answer: {error}"))
        }
        Err(_) if installed => Health::Setup(format!(
            "{name} is installed but not running. Open it on this PC"
        )),
        Err(_) => Health::Setup(format!("{name} is not installed on this PC")),
    }
}

fn app(app: &App, program: &str) -> Health {
    standing(
        app.name,
        app.reach(),
        abilities::under("LOCALAPPDATA", program),
    )
}

pub fn connection_off(
    name: &str,
    reached: io::Result<()>,
    installed: bool,
    running: impl FnOnce() -> bool,
) -> Health {
    match reached {
        Err(error) if error.kind() == io::ErrorKind::NotFound && running() => Health::Setup(
            format!("{name} is running. Switch Slate on in {name} under Customise > Mods"),
        ),
        reached => standing(name, reached, installed),
    }
}

fn lattice(_: &Actions) -> Health {
    let reached = connection_off(
        LATTICE.name,
        LATTICE.reach(),
        abilities::under("LOCALAPPDATA", r"Programs\Lattice\lattice.exe"),
        || {
            processes::names()
                .values()
                .any(|name| name.eq_ignore_ascii_case("lattice.exe"))
        },
    );
    answered(&LATTICE, reached)
}

pub fn answered(app: &App, reached: Health) -> Health {
    match reached {
        Health::Ready(words) => match app.ask(&json!({"op": "subscribe"})) {
            Ok(_) => Health::Ready(words),
            Err(problem) => Health::Setup(problem),
        },
        reached => reached,
    }
}

fn beacon(_: &Actions) -> Health {
    app(&BEACON, r"Beacon\app\beacon-app.exe")
}

fn voice(actions: &Actions) -> Health {
    match discord::set_up() {
        Some(true) => Health::of(actions.discord.check().map(|()| "Connected".to_owned())),
        Some(false) => Health::Trouble("Sign in again, then press Authorize in Discord".to_owned()),
        None => Health::Setup("Not set up".to_owned()),
    }
}

fn docker(_: &Actions) -> Health {
    if Path::new(r"\\.\pipe\docker_engine").exists() {
        Health::Ready("Connected".to_owned())
    } else if abilities::under("ProgramFiles", r"Docker\Docker\Docker Desktop.exe") {
        Health::Trouble("Docker Desktop is not running".to_owned())
    } else {
        Health::Absent("Docker Desktop is not installed on this PC".to_owned())
    }
}

fn github(_: &Actions) -> Health {
    match std::process::Command::new("gh")
        .args(["auth", "status", "--active"])
        .creation_flags(crate::actions::CREATE_NO_WINDOW)
        .output()
    {
        Ok(done) if done.status.success() => Health::Ready("Connected".to_owned()),
        Ok(_) => Health::Setup("Not signed in. Run gh auth login in a terminal".to_owned()),
        Err(_) => Health::Absent("The GitHub command line tool is not installed".to_owned()),
    }
}

pub fn usb_health(_: &Actions) -> Health {
    usb::health().map_or_else(Health::Setup, Health::Ready)
}

pub fn approvals_health(actions: &Actions) -> Health {
    match approvals::window(actions.config().folder(), &json!({"do": "approvals.list"})) {
        Ok(known) => match known["agents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|agent| agent["on"] == true)
            .count()
        {
            0 => Health::Setup("Not on for any agent".to_owned()),
            1 => Health::Ready("On for 1 agent".to_owned()),
            count => Health::Ready(format!("On for {count} agents")),
        },
        Err(why) => Health::Trouble(why),
    }
}

pub struct Mods {
    hub: Arc<Hub>,
    config: Arc<Config>,
    all: Vec<&'static Mod>,
    switched: Vec<(&'static str, Switched)>,
    checked: Mutex<HashMap<&'static str, Health>>,
}

impl Mods {
    pub fn new(
        hub: Arc<Hub>,
        config: Arc<Config>,
        more: Vec<&'static Mod>,
        switched: Vec<(&'static str, Switched)>,
    ) -> Self {
        let mods = Self {
            hub,
            config,
            all: BUILT_IN.iter().chain(more).collect(),
            switched,
            checked: Mutex::default(),
        };
        let off_at_first = mods
            .all
            .iter()
            .filter(|one| one.off_at_first)
            .map(|one| one.id)
            .collect::<Vec<_>>();
        if mods.config.read(|settings| {
            off_at_first
                .iter()
                .any(|id| !settings.introduced.contains(*id))
        }) && let Err(error) = mods
            .config
            .update(|settings| settings.introduce(mods.config.fresh, &off_at_first))
        {
            crate::log::write(&format!("The settings were not saved: {error}"));
        }
        mods.apply();
        mods
    }

    fn off(&self) -> impl Iterator<Item = &'static Mod> + '_ {
        self.all
            .iter()
            .copied()
            .filter(|one| !self.config.allows(one.id))
    }

    fn hidden(&self, held: fn(&'static Mod) -> &'static [&'static str]) -> BTreeSet<&'static str> {
        let kept = self
            .all
            .iter()
            .copied()
            .filter(|one| self.config.allows(one.id))
            .flat_map(held)
            .collect::<HashSet<_>>();
        self.off()
            .flat_map(held)
            .filter(|one| !kept.contains(*one))
            .copied()
            .collect()
    }

    fn apply(&self) {
        let topics = self.hidden(|one| one.topics);
        self.hub.publish(
            "off",
            &json!({"topics": topics, "actions": self.hidden(|one| one.actions)}),
        );
        self.hub.turn_off(topics.into_iter().collect());
    }

    pub fn hides(&self, topic: &str) -> Option<String> {
        let hidden = self.hidden(|one| one.topics);
        self.off()
            .find(|one| hidden.contains(topic) && one.topics.contains(&topic))
            .map(|one| format!("{} is switched off in Slate on the PC", one.name))
    }

    pub fn refuses(&self, action: &str) -> Option<String> {
        let family = action.split('.').next().unwrap_or_default();
        let hidden = self.hidden(|one| one.actions);
        self.off()
            .find(|one| {
                one.actions
                    .iter()
                    .any(|held| (*held == family || *held == action) && hidden.contains(held))
            })
            .map(|one| format!("{} is switched off in Slate on the PC", one.name))
    }

    pub fn link(&self, id: &str) -> Result<&'static str, String> {
        Some(self.find(id)?.get)
            .filter(|link| !link.is_empty())
            .ok_or_else(|| format!("{id} has nothing to get"))
    }

    pub fn look(&self, actions: &Actions) -> Result<(), String> {
        self.all
            .iter()
            .filter(|one| one.personal.is_some() || !one.get.is_empty() && one.check.is_some())
            .try_for_each(|one| self.check(actions, Some(one.id)))
    }

    pub fn owners(&self) -> HashMap<&'static str, &'static Mod> {
        self.all
            .iter()
            .flat_map(|one| one.services.iter().map(move |service| (*service, *one)))
            .collect()
    }

    #[cfg(test)]
    pub fn all(&self) -> &[&'static Mod] {
        &self.all
    }

    fn find(&self, id: &str) -> Result<&'static Mod, String> {
        self.all
            .iter()
            .find(|one| one.id == id)
            .copied()
            .ok_or_else(|| format!("unknown mod {id}"))
    }

    fn health(&self, one: &Mod, services: &Services) -> (&'static str, String) {
        if !self.config.allows(one.id) {
            return ("off", "Off".to_owned());
        }
        let set_up = |id: &&str| !self.config.accounts(id).is_empty();
        if one.needed > 0 && !one.services.iter().take(one.needed).any(set_up) {
            let words = if one.get.is_empty() {
                "Not set up".to_owned()
            } else {
                format!("Needs setting up. Add your {} access token below", one.name)
            };
            return ("setup", words);
        }
        if let Some(health) = self.checked.lock().unwrap().get(one.id) {
            let (kind, words) = health.shown();
            return (kind, words.to_owned());
        }
        match services.last(&self.config, one.services) {
            Some(Ok(said)) => ("ready", said),
            Some(Err(why)) => ("trouble", why),
            None if one.services.iter().any(set_up) => ("ready", "Set up".to_owned()),
            None => ("ready", "Ready".to_owned()),
        }
    }

    pub fn state(&self, services: &Services) -> Value {
        self.all
            .iter()
            .map(|one| {
                let (kind, words) = self.health(one, services);
                json!({
                    "group": one.group,
                    "id": one.id,
                    "name": one.name,
                    "about": one.about,
                    "icon": one.icon,
                    "topics": one.topics,
                    "actions": one.actions,
                    "services": one.services,
                    "rules": routines::rule_values(one.topics),
                    "on": self.config.allows(one.id),
                    "link": !one.get.is_empty(),
                    "state": kind,
                    "words": words,
                })
            })
            .collect()
    }

    pub fn check(&self, actions: &Actions, only: Option<&str>) -> Result<(), String> {
        let asked = match only {
            Some(id) => vec![self.find(id)?],
            None => self.all.clone(),
        };
        thread::scope(|scope| {
            for one in asked.into_iter().filter(|one| self.config.allows(one.id)) {
                scope.spawn(move || {
                    if only.is_some() {
                        actions.services.check_all(&self.config, one.services);
                    }
                    if let Some(health) = one.look(actions) {
                        self.checked.lock().unwrap().insert(one.id, health);
                    }
                });
            }
        });
        Ok(())
    }

    pub fn forget(&self, service: &str) {
        self.checked.lock().unwrap().retain(|id, _| {
            self.find(id)
                .is_ok_and(|one| !one.services.contains(&service))
        });
    }

    pub fn turn(&self, id: &str, on: bool) -> Result<(), String> {
        let one = self.find(id)?;
        self.config
            .update(|settings| settings.switch(one.id, on))
            .map_err(|error| format!("The settings were not saved: {error}"))?;
        self.apply();
        self.checked.lock().unwrap().remove(one.id);
        for (_, run) in self.switched.iter().filter(|(of, _)| *of == one.id) {
            run(on);
        }
        Ok(())
    }
}
