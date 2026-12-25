use crate::collect::batteries;
use crate::collect::clipboard::Clipboard;
use crate::collect::discord::Discord;
use crate::collect::docker::Docker;
use crate::collect::games::Games;
use crate::collect::github::GitHub;
use crate::collect::library::spotify_web::Web;
use crate::collect::media::Media;
use crate::collect::monitors::Monitors;
use crate::collect::network::Network;
use crate::collect::openwindows::OpenWindows;
use crate::collect::power::Power;
use crate::collect::privacy::Privacy;
use crate::collect::quotas::Quotas;
use crate::collect::routines;
use crate::collect::sensors::abilities::{self, Pc};
use crate::collect::shadowplay::ShadowPlay;
use crate::collect::sonar::Sonar;
use crate::collect::spotify::Spotify;
use crate::collect::{agents, audio, front, lattice, pad, process, startup, stats, weather};
use crate::config::{Access, Config};
use crate::hub::Hub;
use crate::input::{self, Held};
use crate::local::BEACON;
use crate::mods::Mods;
use crate::overlay::{self, Tone};
use crate::registry::{Family, Registry, Stream};
use crate::services::Services;
use crate::wait::until;
use crate::{apps, keys, tray};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND,
};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Actions {
    hub: Arc<Hub>,
    config: Arc<Config>,
    pub media: Arc<Media>,
    pub batteries: Arc<batteries::Store>,
    pub sonar: Arc<Sonar>,
    pub spotify: Arc<Spotify>,
    pub shadowplay: Arc<ShadowPlay>,
    power: Arc<Power>,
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
    pub mods: Mods,
    families: HashMap<&'static str, Family>,
    pub streams: HashMap<&'static str, Stream>,
}

impl Actions {
    pub fn new(registry: Registry) -> Self {
        let Registry {
            hub,
            config,
            families,
            streams,
            mut services,
            mods,
            mut switches,
            ..
        } = registry;
        let folder = config.folder().to_owned();
        let discord = Arc::new(Discord::new(hub.clone(), config.clone()));
        let power = Arc::new(Power::new(hub.clone()));
        let (calls, plans) = (discord.clone(), power.clone());
        switches.push(("discord", Box::new(move |_| calls.restart())));
        let live = hub.clone();
        switches.push((
            "beacon",
            Box::new(move |on| {
                if !on {
                    live.publish("agents", &json!({"running": false}));
                }
            }),
        ));
        switches.push((
            "power",
            Box::new(move |on| {
                if !on {
                    plans.drop_plan();
                }
            }),
        ));
        let mods = Mods::new(hub.clone(), config.clone(), mods, switches);
        services.owners = mods.owners();
        let spotify = Arc::new(Spotify::with(Web::new(config.clone()), config.personal()));
        let actions = Self {
            power,
            discord,
            hub,
            windows: Arc::default(),
            docker: Arc::default(),
            github: Arc::default(),
            monitors: Arc::default(),
            network: Arc::new(Network::new(config.clone())),
            privacy: Arc::default(),
            clipboard: Arc::new(Clipboard::new(config.clone())),
            games: Arc::new(Games::new(config.clone())),
            quotas: Arc::new(Quotas::new(config.clone())),
            config,
            media: Arc::default(),
            batteries: Arc::new(batteries::Store::open(&folder)),
            sonar: Arc::new(Sonar::new()),
            spotify,
            shadowplay: Arc::new(ShadowPlay::new()),
            services,
            mods,
            families,
            streams,
        };
        actions.set_locked(false);
        actions
    }

    pub fn allows(&self, action: &str) -> bool {
        self.mods.refuses(action).is_none()
    }

    pub fn config(&self) -> &Arc<Config> {
        &self.config
    }

    pub fn set_locked(&self, locked: bool) {
        self.now(|pc| pc.locked = locked);
    }

    pub fn set_dark(&self, dark: bool) {
        self.now(|pc| pc.dark = dark);
    }

    pub fn set_asleep(&self, asleep: bool) {
        self.now(|pc| pc.asleep = asleep);
    }

    fn now(&self, change: impl FnOnce(&mut Pc)) {
        abilities::publish(&self.hub, &self.config, change);
        routines::wake_rules();
    }

    pub fn run(&self, message: &Value, held: &mut Held) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        if action != "talk.gone"
            && let Some(why) = self.mods.refuses(action)
        {
            return Err(why);
        }
        self.carry_out(message, held)
    }

    pub fn carry_out(&self, message: &Value, held: &mut Held) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        let text = |key: &str| {
            message[key]
                .as_str()
                .ok_or_else(|| format!("{action} needs {key}"))
        };
        let then_poke = |topic: &'static str, done: Result<Value, String>| {
            if !looks(action) {
                self.hub.poke(topic);
            }
            done
        };
        match family(message) {
            "mods" => self.mod_request(message),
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
                overlay::tell(Tone::News, text("text")?);
                Ok("Shown on the PC".into())
            }
            "open" => apps::open(text("app")?).map(Value::from),
            "link" => apps::open_link(text("url")?).map(Value::from),
            "command" => command(&self.config, text("name")?).map(Value::from),
            "system" => self.system(text("what")?).map(Value::from),
            "agents" => agents::act(&BEACON, message),
            "quotas" => then_poke("quotas", self.quotas.act(message)),
            "lattice" => lattice::act(message).map(Value::from),
            "process" => then_poke("processes", process::act(message)),
            "startup" => then_poke("startup", startup::act(message).map(Value::from)),
            "disk" => open_drive(text("drive")?).map(Value::from),
            "folder" => open_folder(text("path")?).map(Value::from),
            "place" => {
                let done = if action == "place.forget" {
                    weather::forget(&self.config, message)
                } else {
                    weather::choose(&self.config, message)
                };
                pad::refresh();
                then_poke("weather", done.map(Value::from))
            }
            "places" => weather::search(text("query")?),
            "apps" => apps::grouped(self.games.owner()),
            "icon" => apps::icon(message),
            "commands" => Ok(self
                .config
                .read(|settings| settings.commands.keys().cloned().collect())),
            other => {
                let family = self
                    .families
                    .get(other)
                    .ok_or_else(|| format!("unknown action {action}"))?;
                family
                    .topics
                    .iter()
                    .fold((family.act)(message), |done, topic| then_poke(topic, done))
            }
        }
    }

    fn mod_request(&self, message: &Value) -> Result<Value, String> {
        match message["act"].as_str().unwrap_or_default() {
            "mods.list" => {
                self.mods.look(self)?;
                Ok(self.mods.state(&self.services))
            }
            "mods.turn" => {
                let id = message["id"].as_str().ok_or("mods.turn needs id")?;
                let on = message["on"].as_bool().ok_or("mods.turn needs on")?;
                self.turn(id, on)?;
                Ok(self.mods.state(&self.services))
            }
            other => Err(format!("unknown mods action {other}")),
        }
    }

    pub fn turn(&self, id: &str, on: bool) -> Result<(), String> {
        self.mods.turn(id, on)?;
        if self.mods.link(id).is_ok() {
            self.mods.check(self, Some(id))?;
        }
        self.now(|_| {});
        routines::wake();
        pad::refresh();
        Ok(())
    }

    fn system(&self, what: &str) -> Result<String, String> {
        match what {
            "lock" => {
                unsafe { LockWorkStation() }.map_err(|error| error.message())?;
                until(Duration::from_secs(4), || abilities::now().locked)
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
            "hibernate" => {
                if !abilities::hibernates() {
                    return Err("Hibernation is off in Windows on this PC".to_owned());
                }
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(500));
                    if let Err(error) = hibernate() {
                        crate::log::write(&error);
                    }
                });
                Ok("The PC is going to hibernate".to_owned())
            }
            "restart" | "shutdown" | "stay" => self
                .power
                .act(&if what == "stay" {
                    json!({"act": "power.cancel"})
                } else {
                    json!({"act": "power.plan", "what": what, "after": 10})
                })
                .map(|said| said.as_str().unwrap_or_default().to_owned()),
            other => Err(format!("unknown system action {other}")),
        }
    }
}

pub fn command(config: &Config, name: &str) -> Result<String, String> {
    let command = config
        .read(|settings| settings.commands.get(name).cloned())
        .ok_or_else(|| format!("“{name}” is not in the PC's config.json"))?;
    routines::run_command(name, &command, None)
}

fn folder(typed: &str) -> Result<&str, String> {
    let path = typed.trim().trim_matches('"');
    let there = !path.starts_with(r"\\") && !path.contains('"') && Path::new(path).is_absolute();
    (there && Path::new(path).is_dir())
        .then_some(path)
        .ok_or_else(|| format!("“{path}” is not a folder on this PC"))
}

fn open_folder(typed: &str) -> Result<String, String> {
    let path = folder(typed)?;
    process::show_in_explorer(&format!("\"{path}\""), path)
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

pub fn hibernate() -> Result<(), String> {
    unsafe { SetSuspendState(true, false, false) }
        .then_some(())
        .ok_or_else(|| "Windows refused to hibernate".to_owned())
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

fn looks(action: &str) -> bool {
    matches!(
        action,
        "agenda"
            | "agenda.calendars"
            | "agenda.details"
            | "agenda.range"
            | "app"
            | "apps"
            | "avatar"
            | "batteries.history"
            | "batteries.list"
            | "browse"
            | "browse.chat"
            | "browse.keys"
            | "mods.list"
            | "calendars.range"
            | "camera.frame"
            | "clip.picture"
            | "commands"
            | "console.keys"
            | "device.keys"
            | "docker.logs"
            | "front"
            | "game.cover"
            | "game.list"
            | "ha.dashboard"
            | "ha.entities"
            | "ha.history"
            | "icon"
            | "jellyfin.art"
            | "jellyfin.browse"
            | "listen"
            | "mailtext"
            | "midi.keys"
            | "mqtt.actions"
            | "news.article"
            | "news.picture"
            | "obs.keys"
            | "osc.keys"
            | "pad.state"
            | "photos.list"
            | "photos.picture"
            | "picture.get"
            | "places"
            | "plex.art"
            | "plex.browse"
            | "printer.files"
            | "printer.list"
            | "printer.picture"
            | "process.info"
            | "radio.keys"
            | "radio.picture"
            | "routine.choices"
            | "senses.state"
            | "rules.kinds"
            | "rules.actions"
            | "rules.power"
            | "rules.presets"
            | "sound.keys"
            | "spotify.playlists"
            | "steammore.games"
            | "steammore.picture"
            | "stocks.chart"
            | "tablet.battery"
            | "trellocard"
            | "voice.state"
            | "webpage.file"
            | "webpage.load"
            | "webpage.widgets"
            | "workflow.list"
    )
}

pub fn permit(access: Access, message: &Value) -> Result<(), String> {
    match access {
        Access::Everything => Ok(()),
        _ if looks(message["act"].as_str().unwrap_or_default()) => Ok(()),
        Access::Media
            if matches!(
                family(message),
                "media"
                    | "spotify"
                    | "sleeptimer"
                    | "audio"
                    | "sonar"
                    | "device"
                    | "console"
                    | "sound"
                    | "radio"
                    | "plex"
                    | "jellyfin"
            ) =>
        {
            Ok(())
        }
        Access::Media => {
            Err("This device may only control media and sound. Change that on the PC".to_owned())
        }
        Access::Look => Err("This device may only look. Change that on the PC".to_owned()),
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
    use serde_json::json;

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
            "process.end",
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
    fn only_a_folder_on_this_pc_is_opened() {
        let temp = std::env::temp_dir();
        let temp = temp.to_str().unwrap();
        assert_eq!(folder(&format!(" \"{temp}\" ")), Ok(temp));
        let program = std::env::current_exe().unwrap();
        for typed in [
            "",
            "Windows",
            r"C:\no such folder",
            r"\\server\share",
            "C:\\Windows\" /select,C:\\",
            program.to_str().unwrap(),
        ] {
            assert!(folder(typed).is_err(), "{typed}");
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
