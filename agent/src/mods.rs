use crate::actions::Actions;
use crate::collect::bridge::usb;
use crate::collect::personal::Personal;
use crate::collect::sensors::abilities;
use crate::collect::{discord, routines, shadowplay};
use crate::config::Config;
use crate::hub::Hub;
use crate::icons;
use crate::services::Services;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};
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

pub fn on_the_pc(id: &str) -> Value {
    json!({"title": "Set up on the PC", "act": "mods.show", "id": id})
}

pub struct Known {
    pub found: fn() -> bool,
    pub app: &'static str,
    pub offer: &'static str,
    pub signs_in: bool,
}

pub struct Offer {
    pub id: &'static str,
    pub app: &'static str,
    pub about: &'static str,
    pub at_the_pc: bool,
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
    pub known: Option<&'static Known>,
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
            known: None,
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

    pub const fn well_known(mut self, known: &'static Known) -> Self {
        self.known = Some(known);
        self
    }

    fn found(&self) -> bool {
        self.known.is_some_and(|known| (known.found)())
    }

    fn offer(&self, config: &Config) -> Option<Offer> {
        let (app, about) = match (self.known, self.personal) {
            (Some(known), _) if self.found() => (known.app, known.offer),
            (None, Some(personal)) if personal.works() => (self.name, self.about),
            _ => return None,
        };
        Some(Offer {
            id: self.id,
            app,
            about,
            at_the_pc: self.unfinished(config),
        })
    }

    pub fn unfinished(&self, config: &Config) -> bool {
        if self.id == "discord" {
            return discord::set_up().is_none();
        }
        (self.needed > 0 || self.known.is_some_and(|known| known.signs_in))
            && self
                .services
                .iter()
                .all(|service| config.accounts(service).is_empty())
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
pub const EXTRA: &str = "Added mods";

pub static BUILT_IN: [Mod; 23] = [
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
        "Which app is listening or watching, and leaving a call",
        icons::MIC,
        &["privacy", "call"],
        &["privacy", "call"],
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
        PC,
        "downloads",
        "Downloads",
        "What is downloading and installing, and how long it takes",
        icons::DOWNLOAD,
        &["downloads"],
        &["downloads"],
    )
    .services(&["downloads"]),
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
        "What is open on the PC and where, and a part of a window live on a device",
        icons::WINDOWS,
        &["windows"],
        &["window", "windowpart"],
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
        &["media", "art", "sleeptimer", "film"],
        &["media", "sleeptimer", "film"],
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
    .services(&["spotify"])
    .checked(spotify)
    .well_known(&Known {
        found: abilities::spotify_found,
        app: "Spotify",
        offer: "Likes, playlists and the queue. Needs one sign-in at Spotify, on the PC",
        signs_in: true,
    }),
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
    .checked(sonar)
    .well_known(&Known {
        found: abilities::sonar_found,
        app: "SteelSeries Sonar",
        offer: "Its channels, devices and presets. Slate only asks SteelSeries GG on this PC",
        signs_in: false,
    }),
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
        "discord",
        "Discord",
        "Your call, voice settings and channels to join",
        icons::MESSAGE,
        &["discord", "discordlist"],
        &["discord", "talk", "browse", "avatar"],
    )
    .checked(voice)
    .well_known(&Known {
        found: abilities::discord_found,
        app: "Discord",
        offer: "Your call, with mute and deafen. Needs one sign-in at Discord, on the PC",
        signs_in: true,
    }),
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

fn spotify(actions: &Actions) -> Health {
    if let Some(helper) = actions.spotify.helper() {
        return Health::Ready(format!("Through {}", helper.name()));
    }
    let config = actions.config();
    match actions.services.last(config, &["spotify"]) {
        Some(done) => Health::of(done),
        None if config.account("spotify").is_some() => Health::Ready("Set up".to_owned()),
        None => Health::Setup("Not set up".to_owned()),
    }
}

fn sonar(actions: &Actions) -> Health {
    match actions.sonar.address() {
        Ok(_) => Health::Ready("Connected".to_owned()),
        Err(_) => Health::Absent(actions.sonar.missing().0.to_owned()),
    }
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

fn voice(actions: &Actions) -> Health {
    match discord::set_up() {
        Some(true) => Health::of(actions.discord.check().map(|()| "Connected".to_owned())),
        Some(false) => Health::Trouble("Sign in again, then press Authorize in Discord".to_owned()),
        None => Health::Setup("Not set up".to_owned()),
    }
}

pub fn usb_health(_: &Actions) -> Health {
    usb::health().map_or_else(Health::Setup, Health::Ready)
}

pub struct Mods {
    hub: Arc<Hub>,
    config: Arc<Config>,
    all: RwLock<Vec<&'static Mod>>,
    switched: RwLock<Vec<(&'static str, Switched)>>,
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
            all: RwLock::default(),
            switched: RwLock::default(),
            checked: Mutex::default(),
        };
        mods.adopt(BUILT_IN.iter().chain(more).collect(), switched);
        mods
    }

    pub fn adopt(&self, more: Vec<&'static Mod>, switched: Vec<(&'static str, Switched)>) {
        let off_at_first = more
            .iter()
            .filter(|one| one.off_at_first || one.known.is_some() && self.config.fresh)
            .map(|one| one.id)
            .collect::<Vec<_>>();
        if self.config.read(|settings| {
            settings.offered.is_none()
                || off_at_first
                    .iter()
                    .any(|id| !settings.introduced.contains(*id))
        }) && let Err(error) = self.config.update(|settings| {
            settings.introduce(&off_at_first);
            if settings.offered.is_none() {
                settings.offered = Some(&settings.off - &settings.introduced);
            }
        }) {
            crate::log::write(&format!("The settings were not saved: {error}"));
        }
        self.all.write().unwrap().extend(more);
        self.switched.write().unwrap().extend(switched);
        self.apply();
    }

    pub fn abandon(&self, id: &str) {
        self.all.write().unwrap().retain(|one| one.id != id);
        self.switched.write().unwrap().retain(|(of, _)| *of != id);
        self.checked.lock().unwrap().remove(id);
        self.apply();
    }

    pub fn offers(&self) -> Vec<Offer> {
        self.off()
            .filter(|one| {
                self.config.read(|settings| {
                    !settings
                        .offered
                        .as_ref()
                        .is_some_and(|offered| offered.contains(one.id))
                })
            })
            .filter_map(|one| one.offer(&self.config))
            .collect()
    }

    pub fn answered(&self, ids: &[&str]) -> Result<(), String> {
        self.config
            .update(|settings| ids.iter().for_each(|id| settings.answered(id)))
            .map_err(|error| format!("The settings were not saved: {error}"))
    }

    fn off(&self) -> impl Iterator<Item = &'static Mod> + '_ {
        self.all()
            .into_iter()
            .filter(|one| !self.config.allows(one.id))
    }

    fn hidden(&self, held: fn(&'static Mod) -> &'static [&'static str]) -> BTreeSet<&'static str> {
        let kept = self
            .all()
            .into_iter()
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
            &json!({
                "topics": topics,
                "actions": self.hidden(|one| one.actions),
                "mods": self
                    .off()
                    .map(|one| json!({
                        "id": one.id,
                        "name": one.name,
                        "topics": one.topics,
                        "actions": one.actions,
                    }))
                    .collect::<Vec<_>>(),
            }),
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
        self.all()
            .into_iter()
            .filter(|one| one.personal.is_some())
            .try_for_each(|one| self.check(actions, Some(one.id)))
    }

    pub fn owners(&self) -> HashMap<&'static str, &'static Mod> {
        self.all()
            .into_iter()
            .flat_map(|one| one.services.iter().map(move |service| (*service, one)))
            .collect()
    }

    pub fn all(&self) -> Vec<&'static Mod> {
        self.all.read().unwrap().clone()
    }

    pub fn find(&self, id: &str) -> Result<&'static Mod, String> {
        self.all()
            .into_iter()
            .find(|one| one.id == id)
            .ok_or_else(|| format!("unknown mod {id}"))
    }

    fn health(&self, one: &Mod, services: &Services) -> (&'static str, String) {
        if !self.config.allows(one.id) {
            let words = if one.found() {
                "Off. Found on this PC"
            } else {
                "Off"
            };
            return ("off", words.to_owned());
        }
        let set_up = |id: &&str| !self.config.accounts(id).is_empty();
        if one.needed > 0 && !one.services.iter().take(one.needed).any(set_up) {
            return ("setup", "Not set up".to_owned());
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
        let offers = self.offers();
        self.all()
            .into_iter()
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
                    "offered": offers.iter().find(|offer| offer.id == one.id).map(|offer| offer.about),
                    "reads": one.known.filter(|known| !known.signs_in).map(|known| known.offer),
                    "added": one.personal.is_some_and(Personal::is_program),
                    "state": kind,
                    "words": words,
                })
            })
            .collect()
    }

    pub fn check(&self, actions: &Actions, only: Option<&str>) -> Result<(), String> {
        let asked = match only {
            Some(id) => vec![self.find(id)?],
            None => self.all(),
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
            .update(|settings| {
                settings.switch(one.id, on);
                settings.answered(one.id);
            })
            .map_err(|error| format!("The settings were not saved: {error}"))?;
        self.apply();
        self.checked.lock().unwrap().remove(one.id);
        for (_, run) in self
            .switched
            .read()
            .unwrap()
            .iter()
            .filter(|(of, _)| *of == one.id)
        {
            run(on);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static LAMPS: Mod = Mod::new(HOME, "lamps", "Lamps", "", "", &["lamps"], &["lamps"])
        .well_known(&Known {
            found: || true,
            app: "Lamps",
            offer: "Asks the lamps",
            signs_in: false,
        });

    #[test]
    fn a_found_app_is_offered_once_and_stays_off_until_somebody_says_yes() {
        let folder = std::env::temp_dir().join(format!("slate-offers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let offered = |mods: &Mods| mods.offers().iter().any(|one| one.id == "lamps");
        let start = || {
            Mods::new(
                Arc::default(),
                Arc::new(Config::at(folder.clone()).unwrap()),
                vec![&LAMPS],
                Vec::new(),
            )
        };
        let mods = start();
        assert!(offered(&mods) && !mods.config.allows("lamps"));
        assert_eq!(
            mods.hub.last("off").unwrap()["mods"]
                .as_array()
                .unwrap()
                .iter()
                .find(|one| one["id"] == "lamps")
                .unwrap()["name"],
            "Lamps"
        );
        mods.answered(&["lamps"]).unwrap();
        assert!(!offered(&mods) && !mods.config.allows("lamps"));
        assert!(!offered(&start()));
        mods.turn("lamps", true).unwrap();
        assert!(mods.config.allows("lamps") && !offered(&mods));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_somebody_switched_off_before_is_not_offered_after_an_update() {
        let folder = std::env::temp_dir().join(format!("slate-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (settings, expected) in [
            (r#"{"off":["lamps"]}"#, false),
            (r#"{"off":["lamps"],"introduced":["lamps"]}"#, true),
        ] {
            std::fs::write(folder.join("config.json"), settings).unwrap();
            let mods = Mods::new(
                Arc::default(),
                Arc::new(Config::at(folder.clone()).unwrap()),
                vec![&LAMPS],
                Vec::new(),
            );
            assert_eq!(mods.offers().iter().any(|one| one.id == "lamps"), expected);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
