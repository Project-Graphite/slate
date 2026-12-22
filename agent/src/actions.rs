use crate::collect::media::Media;
use crate::collect::sonar::Sonar;
use crate::collect::{agents, audio, lattice, processes, weather};
use crate::config::Config;
use crate::hub::Hub;
use crate::{apps, keys, server};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::os::windows::process::CommandExt;
use std::sync::Arc;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Actions {
    hub: Arc<Hub>,
    config: Arc<Config>,
    pub media: Arc<Media>,
    pub sonar: Arc<Sonar>,
}

impl Actions {
    pub fn new(hub: Arc<Hub>, config: Arc<Config>) -> Self {
        let actions = Self {
            hub,
            config,
            media: Arc::default(),
            sonar: Arc::new(Sonar::new()),
        };
        actions.set_locked(false);
        actions
    }

    pub fn set_locked(&self, locked: bool) {
        self.hub.publish(
            "pc",
            &json!({"name": server::computer_name(), "locked": locked}),
        );
    }

    pub fn run(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        let text = |key: &str| {
            message[key]
                .as_str()
                .ok_or_else(|| format!("{action} needs {key}"))
        };
        match family(message) {
            "media" => self
                .media
                .act(action.trim_start_matches("media."), &message["value"])?,
            "audio" => {
                audio::act(message)?;
                self.hub.poke("audio");
            }
            "sonar" => {
                let done = self.sonar.act(message);
                self.hub.poke("sonar");
                return done;
            }
            "keys" => keys::press(text("keys")?)?,
            "open" => apps::open(text("app")?)?,
            "link" => apps::open_link(text("url")?)?,
            "command" => self.command(text("name")?)?,
            "system" => system(text("what")?)?,
            "agents" => agents::decide(message)?,
            "lattice" => lattice::act(message)?,
            "end" => {
                let id = message["pid"].as_u64().ok_or("a process is needed")? as u32;
                let born = text("born")?.parse().map_err(|_| "a process is needed")?;
                processes::end(id, born, text("name")?)?;
                self.hub.poke("processes");
            }
            "place" => {
                weather::choose(&self.config, message)?;
                self.hub.poke("weather");
            }
            "places" => return weather::search(text("query")?),
            "apps" => return apps::list().map_err(|error| error.message()),
            "icon" => return apps::icon(message),
            "commands" => {
                return Ok(self
                    .config
                    .read(|settings| settings.commands.keys().cloned().collect()));
            }
            _ => return Err(format!("unknown action {action}")),
        }
        Ok(Value::Null)
    }

    fn command(&self, name: &str) -> Result<(), String> {
        let command = self
            .config
            .read(|settings| settings.commands.get(name).cloned())
            .ok_or_else(|| format!("“{name}” is not in the PC's config.json"))?;
        std::process::Command::new(&command.path)
            .args(&command.args)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

pub fn family(message: &Value) -> &str {
    let action = message["act"].as_str().unwrap_or_default();
    action.split_once('.').map_or(action, |(family, _)| family)
}

pub fn superseded(message: &Value, waiting: &VecDeque<Value>) -> bool {
    message["act"]
        .as_str()
        .is_some_and(|action| action.ends_with(".volume"))
        && waiting.iter().any(|later| {
            ["act", "app", "channel", "side"]
                .iter()
                .all(|key| later[key] == message[key])
        })
}

fn system(what: &str) -> Result<(), String> {
    unsafe {
        match what {
            "lock" => LockWorkStation().map_err(|error| error.message()),
            "displays-off" => PostMessageW(
                Some(HWND_BROADCAST),
                WM_SYSCOMMAND,
                WPARAM(SC_MONITORPOWER as usize),
                LPARAM(2),
            )
            .map_err(|error| error.message()),
            "sleep" => SetSuspendState(false, false, false)
                .then_some(())
                .ok_or_else(|| "Windows refused to sleep".to_owned()),
            other => Err(format!("unknown system action {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
