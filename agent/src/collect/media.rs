use crate::collect::audio;
use crate::collect::lyrics::Song;
use crate::collect::spotify::Spotify;
use crate::hub::Hub;
use crate::server::now_ms;
use crate::wait::until;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Repeat;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::Result;

const TICKS_PER_MS: i64 = 10_000;
const PATIENCE: Duration = Duration::from_millis(2_500);
const ART_LIMIT: u64 = 3 * 1024 * 1024;

pub struct Shown {
    pub id: String,
    pub app: String,
    pub title: String,
    pub playing: bool,
    pub position: i64,
    pub length: i64,
    pub seeks: bool,
    pub nexts: bool,
}

#[derive(Default)]
pub struct Media {
    manager: Mutex<Option<Manager>>,
    chosen: Mutex<Option<String>>,
    wake: Mutex<Option<Sender<bool>>>,
}

struct Subscription {
    session: Session,
    tokens: [i64; 3],
}

impl Subscription {
    fn new(session: Session, changed: &Sender<bool>) -> Result<Self> {
        let (a, b, c) = (changed.clone(), changed.clone(), changed.clone());
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = a.send(true);
                Ok(())
            }))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = b.send(false);
                Ok(())
            }))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = c.send(false);
                Ok(())
            }))?,
        ];
        Ok(Self { session, tokens })
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

impl Media {
    fn manager(&self) -> Result<Manager> {
        let mut manager = self.manager.lock().unwrap();
        if manager.is_none() {
            *manager = Some(Manager::RequestAsync()?.join()?);
        }
        Ok(manager.clone().expect("the manager was just stored"))
    }

    fn find(&self, id: &str) -> Result<Option<Session>> {
        for session in self.manager()?.GetSessions()? {
            if session.SourceAppUserModelId()? == id {
                return Ok(Some(session));
            }
        }
        Ok(None)
    }

    fn session(&self) -> Result<Option<Session>> {
        let chosen = self.chosen.lock().unwrap().clone();
        if let Some(id) = chosen
            && let Some(session) = self.find(&id)?
        {
            return Ok(Some(session));
        }
        let manager = self.manager()?;
        for session in manager.GetSessions()? {
            if session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing {
                return Ok(Some(session));
            }
        }
        Ok(manager.GetCurrentSession().ok())
    }

    pub fn playing(&self) -> Vec<String> {
        let found = || -> Result<Vec<String>> {
            Ok(self
                .manager()?
                .GetSessions()?
                .into_iter()
                .filter(plays)
                .filter_map(|session| Some(session.SourceAppUserModelId().ok()?.to_string()))
                .collect())
        };
        found().unwrap_or_default()
    }

    pub fn of(&self, program: &str) -> Option<Shown> {
        let sessions = self.manager().ok()?.GetSessions().ok()?;
        let of_program = sessions
            .into_iter()
            .filter(|session| {
                session
                    .SourceAppUserModelId()
                    .is_ok_and(|id| belongs(&id.to_string(), program))
            })
            .collect::<Vec<_>>();
        let session = of_program
            .iter()
            .find(|session| plays(session))
            .or(of_program.first())?;
        shown(session)
    }

    pub fn current(&self) -> Option<Shown> {
        shown(&self.session().ok()??)
    }

    pub fn song(&self) -> Option<Song> {
        let session = self.session().ok()??;
        let (state, key) = describe(&session).ok()?;
        let text = |name: &str| state[name].as_str().unwrap_or_default().to_owned();
        Some(Song {
            key,
            title: text("title"),
            artist: text("artist"),
            album: text("album"),
            seconds: state["duration"].as_i64().unwrap_or_default() / 1_000,
        })
    }

    fn players(&self) -> Result<Vec<Value>> {
        self.manager()?
            .GetSessions()?
            .into_iter()
            .map(|session| {
                let id = session.SourceAppUserModelId()?.to_string();
                let properties = session.TryGetMediaPropertiesAsync()?.join()?;
                Ok(json!({
                    "id": id,
                    "app": app_name(&id),
                    "title": properties.Title()?.to_string(),
                    "artist": properties.Artist()?.to_string(),
                    "playing": session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
                }))
            })
            .collect()
    }

    pub fn run(&self, hub: &Hub) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        loop {
            hub.wait_watched("media");
            if let Err(error) = self.follow(hub) {
                crate::log::write(&format!("media: {}", error.message()));
                *self.manager.lock().unwrap() = None;
                hub.rest("media", Duration::from_secs(10));
            }
        }
    }

    fn follow(&self, hub: &Hub) -> Result<()> {
        let manager = self.manager()?;
        let (changed, changes) = channel();
        *self.wake.lock().unwrap() = Some(changed.clone());
        let sender = changed.clone();
        let sessions = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sender.send(false);
            Ok(())
        }))?;
        let mut followed: Vec<Subscription> = Vec::new();
        let mut art = String::new();
        let mut renamed = false;
        let mut resubscribe = true;
        while hub.watched("media") {
            if resubscribe {
                followed = manager
                    .GetSessions()?
                    .into_iter()
                    .filter_map(|session| Subscription::new(session, &changed).ok())
                    .collect();
            }
            match self.session()? {
                Some(session) => {
                    if let Ok((mut state, key)) = describe(&session) {
                        state["players"] = self.players().unwrap_or_default().into();
                        state["followed"] = self.chosen.lock().unwrap().is_none().into();
                        if key != art {
                            hub.poke("lyrics");
                        }
                        if renamed || key != art {
                            hub.publish("art", &json!({"key": key, "image": picture(&session)}));
                            art = key;
                        }
                        hub.publish("media", &state);
                    }
                }
                None => hub.publish("media", &Value::Null),
            }
            renamed = match changes.recv_timeout(Duration::from_secs(5)) {
                Ok(first) => {
                    std::thread::sleep(Duration::from_millis(60));
                    changes.try_iter().fold(first, |any, next| any | next)
                }
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            resubscribe = manager.GetSessions()?.Size()? as usize != followed.len();
        }
        manager.RemoveSessionsChanged(sessions)
    }

    fn choose(&self, id: Option<&str>) -> std::result::Result<String, String> {
        let failed = |error: windows::core::Error| error.message();
        let name = match id {
            Some(id) => {
                self.find(id)
                    .map_err(failed)?
                    .ok_or("That player is gone")?;
                format!("Showing {}", app_name(id))
            }
            None => "Following the active player".to_owned(),
        };
        *self.chosen.lock().unwrap() = id.map(str::to_owned);
        if let Some(wake) = &*self.wake.lock().unwrap() {
            let _ = wake.send(false);
        }
        Ok(name)
    }

    pub fn act(
        &self,
        action: &str,
        message: &Value,
        spotify: &Spotify,
    ) -> std::result::Result<String, String> {
        if action == "choose" {
            return self.choose(message["value"].as_str());
        }
        let session = match message["player"].as_str() {
            Some(id) => self.find(id),
            None => self.session(),
        }
        .map_err(|error| error.message())?
        .ok_or("Nothing is playing")?;
        if action == "nudge" {
            let step = message["step"].as_i64().ok_or("a step is needed")?;
            let id = session
                .SourceAppUserModelId()
                .map_err(|error| error.message())?;
            let app = app_name(&id.to_string());
            return (app == "Spotify")
                .then(|| spotify.nudge(step))
                .flatten()
                .unwrap_or_else(|| audio::nudge(&app, step));
        }
        let now = || {
            describe(&session)
                .map(|(state, _)| state)
                .unwrap_or_default()
        };
        let before = now();
        let value = match (action, &message["value"]) {
            ("shuffle", Value::Null) => json!(before["shuffle"] != true),
            ("repeat", Value::Null) => json!(match before["repeat"].as_str() {
                Some("none") => "list",
                Some("list") => "track",
                _ => "none",
            }),
            (_, value) => value.clone(),
        };
        let done = match action {
            "toggle" => session.TryTogglePlayPauseAsync(),
            "play" => session.TryPlayAsync(),
            "pause" => session.TryPauseAsync(),
            "next" => session.TrySkipNextAsync(),
            "previous" => session.TrySkipPreviousAsync(),
            "seek" => session.TryChangePlaybackPositionAsync(
                value.as_i64().ok_or("seek needs a position")? * TICKS_PER_MS,
            ),
            "shuffle" => session
                .TryChangeShuffleActiveAsync(value.as_bool().ok_or("shuffle needs on or off")?),
            "repeat" => session.TryChangeAutoRepeatModeAsync(match value.as_str() {
                Some("track") => Repeat::Track,
                Some("list") => Repeat::List,
                _ => Repeat::None,
            }),
            other => return Err(format!("unknown media action {other}")),
        };
        match done.and_then(|done| done.join()) {
            Ok(true) => {}
            Ok(false) => return Err("The player declined the request".to_owned()),
            Err(error) => return Err(error.message()),
        }
        let changed = |state: &Value| match action {
            "toggle" => state["playing"] != before["playing"],
            "play" => state["playing"] == true,
            "pause" => state["playing"] == false,
            "next" | "previous" => {
                state["art"] != before["art"]
                    || state["position"].as_i64() < before["position"].as_i64()
                    || action == "previous" && state["updated"] != before["updated"]
            }
            "seek" => state["position"] != before["position"],
            _ => state[action] == value,
        };
        let mut state = before.clone();
        if !until(PATIENCE, || {
            state = now();
            changed(&state)
        }) {
            return Err(format!(
                "{} accepted it, but nothing changed",
                before["app"].as_str().unwrap_or("The player")
            ));
        }
        let title = state["title"].as_str().unwrap_or_default();
        Ok(match action {
            "toggle" | "pause" if state["playing"] == false => "Paused".to_owned(),
            "toggle" | "play" | "next" | "previous" => format!("Playing {title}"),
            "seek" => {
                let seconds = value.as_i64().unwrap_or_default() / 1_000;
                format!("Moved to {}:{:02}", seconds / 60, seconds % 60)
            }
            "shuffle" => format!("Shuffle is {}", if value == true { "on" } else { "off" }),
            _ => match value.as_str() {
                Some("track") => "Repeating this track",
                Some("list") => "Repeating the list",
                _ => "Repeat is off",
            }
            .to_owned(),
        })
    }
}

fn shown(session: &Session) -> Option<Shown> {
    let (state, _) = describe(session).ok()?;
    let text = |key: &str| state[key].as_str().unwrap_or_default().to_owned();
    let number = |key: &str| state[key].as_i64().unwrap_or_default();
    let playing = state["playing"] == true;
    let since = if playing && number("updated") > 0 {
        now_ms() as i64 - number("updated")
    } else {
        0
    };
    Some(Shown {
        id: session.SourceAppUserModelId().ok()?.to_string(),
        app: text("app"),
        title: text("title"),
        playing,
        position: number("position") + since.max(0),
        length: number("duration"),
        seeks: state["canSeek"] == true,
        nexts: state["canNext"] == true,
    })
}

fn belongs(id: &str, program: &str) -> bool {
    let id = id.to_lowercase();
    let stem = program.trim_end_matches(".exe");
    id.contains(stem)
        || match stem {
            "firefox" => id == "308046b0af4a39cb",
            "microsoft.media.player" => id.contains("zunemusic"),
            _ => false,
        }
}

fn plays(session: &Session) -> bool {
    session
        .GetPlaybackInfo()
        .and_then(|playback| playback.PlaybackStatus())
        .is_ok_and(|status| status == Status::Playing)
}

fn describe(session: &Session) -> Result<(Value, String)> {
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let playback = session.GetPlaybackInfo()?;
    let timeline = session.GetTimelineProperties()?;
    let controls = playback.Controls()?;
    let (title, artist, album) = (
        properties.Title()?.to_string(),
        properties.Artist()?.to_string(),
        properties.AlbumTitle()?.to_string(),
    );
    let app = session.SourceAppUserModelId()?.to_string();
    let playing = playback.PlaybackStatus()? == Status::Playing;
    let key = crate::server::hex(
        &crate::identity::sha256(format!("{app}\n{artist}\n{album}\n{title}").as_bytes())[..8],
    );
    let position = timeline.Position()?.Duration / TICKS_PER_MS;
    let updated = timeline.LastUpdatedTime()?.UniversalTime / TICKS_PER_MS - 11_644_473_600_000;
    let state = json!({
        "app": app_name(&app),
        "title": title,
        "artist": artist,
        "album": album,
        "playing": playing,
        "position": position,
        "updated": updated.max(0),
        "duration": timeline.EndTime()?.Duration / TICKS_PER_MS,
        "shuffle": playback.IsShuffleActive().and_then(|on| on.Value()).ok(),
        "repeat": playback.AutoRepeatMode().and_then(|mode| mode.Value()).ok().map(|mode| match mode {
            Repeat::Track => "track",
            Repeat::List => "list",
            _ => "none",
        }),
        "canSeek": controls.IsPlaybackPositionEnabled()?,
        "canNext": controls.IsNextEnabled()?,
        "canPrevious": controls.IsPreviousEnabled()?,
        "art": key,
    });
    Ok((state, key))
}

fn picture(session: &Session) -> Option<String> {
    let stream = session
        .TryGetMediaPropertiesAsync()
        .ok()?
        .join()
        .ok()?
        .Thumbnail()
        .ok()?
        .OpenReadAsync()
        .ok()?
        .join()
        .ok()?;
    let size = stream
        .Size()
        .ok()
        .filter(|size| (1..=ART_LIMIT).contains(size))?;
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(crate::apps::base64(&bytes))
}

fn app_name(id: &str) -> String {
    let name = id
        .rsplit_once('!')
        .map_or(id, |(_, name)| name)
        .trim_end_matches(".exe");
    match name.to_ascii_lowercase().as_str() {
        "spotify" => "Spotify".to_owned(),
        "chrome" => "Chrome".to_owned(),
        "msedge" => "Edge".to_owned(),
        "firefox" => "Firefox".to_owned(),
        "app" => id
            .split(['_', '!'])
            .next()
            .unwrap_or(id)
            .rsplit('.')
            .next()
            .unwrap_or(id)
            .to_owned(),
        _ => name.to_owned(),
    }
}
