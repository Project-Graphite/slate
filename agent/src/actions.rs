use crate::collect::batteries;
use crate::collect::clipboard::Clipboard;
use crate::collect::discord::Discord;
use crate::collect::docker::Docker;
use crate::collect::games::Games;
use crate::collect::github::GitHub;
use crate::collect::media::Media;
use crate::collect::monitors::Monitors;
use crate::collect::network::Network;
use crate::collect::openwindows::OpenWindows;
use crate::collect::power::Power;
use crate::collect::privacy::Privacy;
use crate::collect::quotas::Quotas;
use crate::collect::shadowplay::ShadowPlay;
use crate::collect::sonar::Sonar;
use crate::collect::spotify::Spotify;
use crate::collect::{
    agents, audio, calendar, front, lattice, network, process, processes, startup, stats, weather,
};
use crate::config::{Access, Config};
use crate::features::Features;
use crate::hub::Hub;
use crate::input::{self, Held};
use crate::local::BEACON;
use crate::registry::{Family, Registry};
use crate::services::Services;
use crate::wait::until;
use crate::{apps, keys, server, tray};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::os::windows::process::CommandExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND,
};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const GRACE: &str = "10";

pub struct Actions {
    hub: Arc<Hub>,
    config: Arc<Config>,
    pub media: Arc<Media>,
    pub batteries: Arc<batteries::Store>,
    pub sonar: Arc<Sonar>,
    pub spotify: Arc<Spotify>,
    pub shadowplay: Arc<ShadowPlay>,
    power: Power,
    pub windows: Arc<OpenWindows>,
    pub docker: Arc<Docker>,
    pub github: Arc<GitHub>,
    pub monitors: Arc<Monitors>,
    pub network: Arc<Network>,
    pub privacy: Arc<Privacy>,
    pub clipboard: Arc<Clipboard>,
    pub games: Arc<Games>,
    pub discord: Arc<Discord>,
    pub quotas: Arc<Quotas>,
    pub services: Services,
    pub features: Features,
    families: HashMap<&'static str, Family>,
    locked: AtomicBool,
    dark: AtomicBool,
    asleep: AtomicBool,
}

impl Actions {
    pub fn new(registry: Registry) -> Self {
        let Registry {
            hub,
            config,
            families,
            services,
            features,
            ..
        } = registry;
        let folder = config.folder().to_owned();
        let features = Features::new(hub.clone(), config.clone(), features);
        let actions = Self {
            power: Power::new(hub.clone()),
            discord: Arc::new(Discord::new(hub.clone(), config.clone())),
            hub,
            windows: Arc::default(),
            docker: Arc::default(),
            github: Arc::default(),
            monitors: Arc::default(),
            network: Arc::new(Network::new(config.clone())),
            privacy: Arc::default(),
            clipboard: Arc::new(Clipboard::new(config.clone())),
            games: Arc::new(Games::new(config.clone())),
            config,
            media: Arc::default(),
            batteries: Arc::new(batteries::Store::open(&folder)),
            sonar: Arc::new(Sonar::new()),
            spotify: Arc::default(),
            shadowplay: Arc::new(ShadowPlay::new()),
            quotas: Arc::default(),
            services,
            features,
            families,
            locked: AtomicBool::new(false),
            dark: AtomicBool::new(false),
            asleep: AtomicBool::new(false),
        };
        actions.set_locked(false);
        actions
    }

    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::Relaxed);
        self.publish_pc();
    }

    pub fn set_dark(&self, dark: bool) {
        self.dark.store(dark, Ordering::Relaxed);
        self.publish_pc();
    }

    pub fn set_asleep(&self, asleep: bool) {
        self.asleep.store(asleep, Ordering::Relaxed);
        self.publish_pc();
    }

    fn publish_pc(&self) {
        self.hub.publish(
            "pc",
            &json!({
                "name": server::computer_name(),
                "locked": self.locked.load(Ordering::Relaxed),
                "dark": self.dark.load(Ordering::Relaxed),
                "asleep": self.asleep.load(Ordering::Relaxed),
                "macs": network::macs(),
            }),
        );
    }

    pub fn run(&self, message: &Value, held: &mut Held) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        let text = |key: &str| {
            message[key]
                .as_str()
                .ok_or_else(|| format!("{action} needs {key}"))
        };
        let then_poke = |topic: &'static str, done: Result<Value, String>| {
            self.hub.poke(topic);
            done
        };
        if action != "talk.gone"
            && let Some(why) = self.features.refuses(family(message))
        {
            return Err(why);
        }
        match family(message) {
            "batteries" => then_poke("batteries", self.batteries.act(message)),
            "media" => then_poke(
                "spotify",
                self.media
                    .act(action.trim_start_matches("media."), message, &self.spotify)
                    .map(Value::from),
            ),
            "spotify" => then_poke("spotify", self.spotify.act(message)),
            "audio" => then_poke("audio", audio::act(message)),
            "sonar" => then_poke("sonar", self.sonar.act(message)),
            "capture" => then_poke("capture", self.shadowplay.act(message)),
            "window" => then_poke("windows", self.windows.act(message)),
            "docker" => then_poke("docker", self.docker.act(message)),
            "github" => then_poke("github", self.github.act(message)),
            "monitor" => then_poke("monitors", self.monitors.act(message)),
            "network" => then_poke("network", self.network.act(message)),
            "privacy" => then_poke("privacy", self.privacy.act(message)),
            "clip" => then_poke("clipboard", self.clipboard.act(message)),
            "game" => then_poke("games", self.games.act(message)),
            "discord" | "talk" => self.discord.act(message),
            "browse" => self.discord.browse(message),
            "avatar" => self.discord.picture(message),
            "keys" => {
                if let Some(program) = message["program"].as_str()
                    && front::program().as_deref() != Some(program)
                {
                    return Err("Another app is in front now".to_owned());
                }
                keys::press(text("keys")?).map(Value::from)
            }
            "input" => input::act(message, held),
            "power" => self.power.act(message),
            "front" => Ok(front::open()),
            "notice" => {
                tray::tell(text("text")?);
                Ok("Shown on the PC".into())
            }
            "open" => apps::open(text("app")?).map(Value::from),
            "link" => apps::open_link(text("url")?).map(Value::from),
            "command" => command(&self.config, text("name")?).map(Value::from),
            "system" => self.system(text("what")?).map(Value::from),
            "agents" => agents::act(&BEACON, message),
            "quotas" => then_poke("quotas", self.quotas.act(message)),
            "strata" => then_poke("calendar", calendar::act(message)),
            "agenda" => calendar::look(message),
            "lattice" => lattice::act(message).map(Value::from),
            "process" => then_poke("processes", process::act(message)),
            "startup" => then_poke("startup", startup::act(message).map(Value::from)),
            "disk" => open_drive(text("drive")?).map(Value::from),
            "end" => {
                let id = message["pid"].as_u64().ok_or("a process is needed")? as u32;
                let born = text("born")?.parse().map_err(|_| "a process is needed")?;
                then_poke(
                    "processes",
                    processes::end(id, born, text("name")?).map(Value::from),
                )
            }
            "place" => then_poke(
                "weather",
                if action == "place.forget" {
                    weather::forget(&self.config, message)
                } else {
                    weather::choose(&self.config, message)
                }
                .map(Value::from),
            ),
            "places" => weather::search(text("query")?),
            "apps" => apps::list().map_err(|error| error.message()),
            "icon" => apps::icon(message),
            "commands" => Ok(self
                .config
                .read(|settings| settings.commands.keys().cloned().collect())),
            other => {
                let family = self
                    .families
                    .get(other)
                    .ok_or_else(|| format!("unknown action {action}"))?;
                let done = (family.act)(message);
                family.topics.iter().for_each(|topic| self.hub.poke(topic));
                done
            }
        }
    }

    fn system(&self, what: &str) -> Result<String, String> {
        match what {
            "lock" => {
                unsafe { LockWorkStation() }.map_err(|error| error.message())?;
                until(Duration::from_secs(4), || {
                    self.locked.load(Ordering::Relaxed)
                })
                .then(|| "The PC is locked".to_owned())
                .ok_or_else(|| "Windows did not lock".to_owned())
            }
            "displays-off" => {
                unsafe {
                    PostMessageW(
                        Some(HWND_BROADCAST),
                        WM_SYSCOMMAND,
                        WPARAM(SC_MONITORPOWER as usize),
                        LPARAM(2),
                    )
                }
                .map_err(|error| error.message())?;
                until(Duration::from_secs(4), tray::displays_off)
                    .then(|| "The displays are off".to_owned())
                    .ok_or_else(|| "The displays stayed on".to_owned())
            }
            "sleep" => {
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(500));
                    if let Err(error) = sleep() {
                        crate::log::write(&error);
                    }
                });
                Ok("The PC is going to sleep".to_owned())
            }
            "restart" => shutdown(&["/r", "/t", GRACE])
                .map(|()| format!("The PC restarts in {GRACE} seconds")),
            "shutdown" => shutdown(&["/s", "/t", GRACE])
                .map(|()| format!("The PC shuts down in {GRACE} seconds")),
            "stay" => shutdown(&["/a"]).map(|()| "The PC stays on".to_owned()),
            other => Err(format!("unknown system action {other}")),
        }
    }
}

pub fn command(config: &Config, name: &str) -> Result<String, String> {
    let command = config
        .read(|settings| settings.commands.get(name).cloned())
        .ok_or_else(|| format!("“{name}” is not in the PC's config.json"))?;
    let mut running = std::process::Command::new(&command.path)
        .args(&command.args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|error| format!("{name} did not start: {error}"))?;
    let mut ended = None;
    until(Duration::from_millis(1_500), || {
        ended = running.try_wait().ok().flatten();
        ended.is_some()
    });
    match ended {
        None => Ok(format!("{name} is running")),
        Some(status) if status.success() => Ok(format!("{name} finished")),
        Some(status) => Err(format!("{name} failed with {status}")),
    }
}

fn open_drive(drive: &str) -> Result<String, String> {
    if !stats::fixed_drives().any(|fixed| fixed == drive) {
        return Err(format!("{drive} is not a disk in this PC"));
    }
    process::show_in_explorer(&format!("{drive}\\"), drive)
}

pub fn sleep() -> Result<(), String> {
    unsafe { SetSuspendState(false, false, false) }
        .then_some(())
        .ok_or_else(|| "Windows refused to sleep".to_owned())
}

pub fn shutdown(arguments: &[&str]) -> Result<(), String> {
    let done = std::process::Command::new("shutdown.exe")
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|error| error.to_string())?;
    match done.code() {
        Some(0) => Ok(()),
        Some(1116) => Err("Nothing was about to shut down".to_owned()),
        _ => Err(format!("Windows refused: {done}")),
    }
}

pub fn permit(access: Access, message: &Value) -> Result<(), String> {
    let looks = matches!(
        message["act"].as_str().unwrap_or_default(),
        "agenda"
            | "agenda.details"
            | "agenda.range"
            | "apps"
            | "avatar"
            | "batteries.history"
            | "browse"
            | "browse.keys"
            | "clip.picture"
            | "commands"
            | "docker.logs"
            | "front"
            | "game.cover"
            | "icon"
            | "places"
            | "process.info"
            | "spotify.playlists"
            | "tablet.battery"
    );
    match access {
        Access::Everything => Ok(()),
        _ if looks => Ok(()),
        Access::Media if matches!(family(message), "media" | "spotify" | "audio" | "sonar") => {
            Ok(())
        }
        Access::Media => {
            Err("This tablet may only control media and sound. Change that on the PC".to_owned())
        }
        Access::Look => Err("This tablet may only look. Change that on the PC".to_owned()),
    }
}

pub fn family(message: &Value) -> &str {
    let action = message["act"].as_str().unwrap_or_default();
    action.split_once('.').map_or(action, |(family, _)| family)
}

pub fn superseded(message: &Value, waiting: &VecDeque<Value>) -> bool {
    let action = message["act"].as_str().unwrap_or_default();
    (action.ends_with(".volume")
        || (["sonar.mix", "monitor.brightness", "monitor.contrast"].contains(&action)
            && message["value"].is_number()))
        && waiting.iter().any(|later| {
            ["act", "app", "channel", "side", "mix", "monitor", "id"]
                .iter()
                .all(|key| later[key] == message[key])
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limited_tablet_is_refused_what_changes_the_pc() {
        let may = |access, act: &str| permit(access, &json!({"act": act})).is_ok();
        for act in [
            "system",
            "keys",
            "input.text",
            "clip.copy",
            "command",
            "open",
            "end",
            "new.thing",
        ] {
            assert!(may(Access::Everything, act), "{act}");
            assert!(!may(Access::Media, act), "{act}");
            assert!(!may(Access::Look, act), "{act}");
        }
        for act in ["media.next", "audio.volume", "sonar.mute", "spotify.play"] {
            assert!(may(Access::Media, act), "{act}");
            assert!(!may(Access::Look, act), "{act}");
        }
        for act in ["icon", "apps", "clip.picture", "game.cover"] {
            assert!(may(Access::Look, act), "{act}");
        }
    }

    #[test]
    fn only_a_newer_volume_for_the_same_fader_replaces_one() {
        let volume = |channel: &str| json!({"act": "sonar.volume", "channel": channel, "value": 5});
        let mute = json!({"act": "sonar.mute", "channel": "game"});
        let waiting = VecDeque::from([mute.clone(), volume("game")]);
        assert!(superseded(&volume("game"), &waiting));
        assert!(!superseded(&volume("chat"), &waiting));
        assert!(!superseded(&mute, &waiting));
    }
}
