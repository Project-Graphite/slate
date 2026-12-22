use crate::config::Config;
use crate::hub::Hub;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

pub struct Feature {
    pub group: &'static str,
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub topics: &'static [&'static str],
    pub actions: &'static [&'static str],
}

pub const TIME: &str = "Time and weather";
pub const PC: &str = "The PC";
pub const CONTROL: &str = "Control the PC";
pub const SOUND: &str = "Sound and media";
pub const WORK: &str = "Work and people";
pub const HOME: &str = "Home";
pub const WEB: &str = "From the web";

pub const fn feature(
    group: &'static str,
    id: &'static str,
    name: &'static str,
    about: &'static str,
    topics: &'static [&'static str],
    actions: &'static [&'static str],
) -> Feature {
    Feature {
        group,
        id,
        name,
        about,
        topics,
        actions,
    }
}

static BUILT_IN: [Feature; 27] = [
    feature(
        TIME,
        "weather",
        "Weather",
        "Now, the next hours and the next days",
        &["weather"],
        &["place"],
    ),
    feature(
        TIME,
        "calendar",
        "Calendar",
        "The month, the agenda, tasks and reminders",
        &["calendar"],
        &["strata", "agenda", "calendar"],
    ),
    feature(
        PC,
        "readings",
        "Readings",
        "Processor, graphics, memory, disks and network, as numbers and graphs",
        &[
            "stats", "sensors", "cores", "graphics", "memory", "adapters", "health", "drives",
            "machine",
        ],
        &["disk"],
    ),
    feature(
        PC,
        "processes",
        "Processes",
        "What uses the PC, with a way to end it",
        &["processes"],
        &["process", "end"],
    ),
    feature(
        PC,
        "batteries",
        "Batteries",
        "The charge of every wireless device",
        &["batteries"],
        &["batteries"],
    ),
    feature(
        PC,
        "startup",
        "Startup apps",
        "What starts with Windows",
        &["startup"],
        &["startup"],
    ),
    feature(
        PC,
        "monitors",
        "Monitors",
        "Brightness, contrast and input of each screen",
        &["monitors"],
        &["monitor"],
    ),
    feature(
        PC,
        "network",
        "Network tools",
        "Connection, ping and waking a device",
        &["network"],
        &["network"],
    ),
    feature(
        PC,
        "privacy",
        "Microphone and camera",
        "Which app is listening or watching",
        &["privacy"],
        &["privacy"],
    ),
    feature(
        PC,
        "games",
        "Games",
        "Your games, ready to launch",
        &["games"],
        &["game"],
    ),
    feature(
        CONTROL,
        "input",
        "Trackpad and keyboard",
        "Moving the pointer, typing and hotkeys from the tablet",
        &["dictation"],
        &["input", "keys", "dictation"],
    ),
    feature(
        CONTROL,
        "open",
        "Open apps and links",
        "Keys that open an app or a page on the PC",
        &[],
        &["open", "link"],
    ),
    feature(
        CONTROL,
        "power",
        "Power and lock",
        "Lock, displays off, sleep, restart and shut down",
        &["power"],
        &["power", "system"],
    ),
    feature(
        CONTROL,
        "windows",
        "Open windows",
        "What is open on the PC, and where",
        &["windows"],
        &["window"],
    ),
    feature(
        CONTROL,
        "clipboard",
        "Clipboard",
        "What the PC copied, and saved snippets",
        &["clipboard"],
        &["clip"],
    ),
    feature(
        CONTROL,
        "front",
        "Pages that follow the PC",
        "The tablet turns to a page when an app comes to the front",
        &["front"],
        &["front"],
    ),
    feature(
        SOUND,
        "media",
        "Now playing",
        "What plays on the PC, with its controls",
        &["media", "art", "sleeptimer"],
        &["media", "sleeptimer"],
    ),
    feature(
        SOUND,
        "spotify",
        "Spotify",
        "Likes, playlists, the queue and Spotify's own volume",
        &["spotify"],
        &["spotify"],
    ),
    feature(
        SOUND,
        "lyrics",
        "Lyrics",
        "Words of the song, looked up at lrclib.net",
        &["lyrics"],
        &[],
    ),
    feature(
        SOUND,
        "audio",
        "Windows mixer",
        "The volume of every app and device",
        &["audio", "peaks"],
        &["audio"],
    ),
    feature(
        SOUND,
        "sonar",
        "SteelSeries Sonar",
        "Channels, devices, presets and the equaliser",
        &["sonar"],
        &["sonar"],
    ),
    feature(
        SOUND,
        "capture",
        "Recording",
        "Recording, clips and screenshots",
        &["capture"],
        &["capture"],
    ),
    feature(
        WORK,
        "agents",
        "Coding agents",
        "Sessions, approvals and tokens",
        &["agents", "lattice", "sessions"],
        &["agents", "lattice", "sessions"],
    ),
    feature(
        WORK,
        "quotas",
        "Plan limits",
        "How much of each plan is used",
        &["quotas"],
        &["quotas"],
    ),
    feature(
        WORK,
        "discord",
        "Discord",
        "Your call, voice settings and channels to join",
        &["discord", "discordlist"],
        &["discord", "talk", "browse", "avatar"],
    ),
    feature(
        WORK,
        "docker",
        "Docker",
        "Containers by project, with start and stop",
        &["docker", "dockerstats"],
        &["docker"],
    ),
    feature(
        WORK,
        "github",
        "GitHub",
        "Reviews, pull requests, checks and notifications",
        &["github"],
        &["github"],
    ),
];

pub struct Features {
    hub: Arc<Hub>,
    config: Arc<Config>,
    all: Vec<&'static Feature>,
}

impl Features {
    pub fn new(hub: Arc<Hub>, config: Arc<Config>, more: Vec<&'static Feature>) -> Self {
        let features = Self {
            hub,
            config,
            all: BUILT_IN.iter().chain(more).collect(),
        };
        features.apply();
        features
    }

    fn off(&self) -> impl Iterator<Item = &'static Feature> + '_ {
        self.all
            .iter()
            .copied()
            .filter(|feature| !self.config.allows(feature.id))
    }

    fn apply(&self) {
        self.hub.publish(
            "off",
            &json!({
                "topics": self.off().flat_map(|feature| feature.topics).collect::<Vec<_>>(),
                "actions": self.off().flat_map(|feature| feature.actions).collect::<Vec<_>>(),
            }),
        );
        self.hub.turn_off(
            self.off()
                .flat_map(|feature| feature.topics)
                .copied()
                .collect::<HashSet<_>>(),
        );
    }

    pub fn hides(&self, topic: &str) -> Option<String> {
        self.off()
            .find(|feature| feature.topics.contains(&topic))
            .map(|feature| format!("{} is turned off in Slate on the PC", feature.name))
    }

    pub fn refuses(&self, family: &str) -> Option<String> {
        self.off()
            .find(|feature| feature.actions.contains(&family))
            .map(|feature| format!("{} is turned off in Slate on the PC", feature.name))
    }

    pub fn state(&self) -> Value {
        self.all
            .iter()
            .map(|feature| {
                json!({
                    "group": feature.group,
                    "id": feature.id,
                    "name": feature.name,
                    "about": feature.about,
                    "actions": feature.actions,
                    "on": self.config.allows(feature.id),
                })
            })
            .collect()
    }

    pub fn turn(&self, id: &str, on: bool) -> Result<(), String> {
        let feature = self
            .all
            .iter()
            .find(|feature| feature.id == id)
            .ok_or_else(|| format!("unknown feature {id}"))?;
        self.config
            .update(|settings| {
                if on {
                    settings.off.remove(feature.id);
                } else {
                    settings.off.insert(feature.id.to_owned());
                }
            })
            .map_err(|error| format!("The settings were not saved: {error}"))?;
        self.apply();
        Ok(())
    }
}
