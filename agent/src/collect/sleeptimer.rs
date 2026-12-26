use super::{audio, routines};
use crate::hub::Hub;
use crate::registry::Registry;
use crate::server::now_ms;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::System::Com::CLSCTX_ALL;

const FADE: Duration = Duration::from_secs(30);
const STEPS: u32 = 30;
const TOUCHED: f32 = 0.015;
const LONGEST: u64 = 480;

#[derive(Default)]
struct Timer {
    turn: AtomicU64,
    ends: Mutex<Option<u64>>,
}

impl Timer {
    fn set(&self, hub: &Hub, ends: Option<u64>) {
        *self.ends.lock().unwrap() = ends;
        hub.publish("sleeptimer", &json!({"ends": ends}));
    }

    fn cancel(&self, hub: &Hub) {
        self.turn.fetch_add(1, Ordering::Relaxed);
        self.set(hub, None);
    }

    fn wait(&self, turn: u64, until: Instant) -> bool {
        while Instant::now() < until {
            if self.turn.load(Ordering::Relaxed) != turn {
                return false;
            }
            thread::sleep(
                until
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(250)),
            );
        }
        self.turn.load(Ordering::Relaxed) == turn
    }
}

pub fn register(registry: &mut Registry) {
    let timer = Arc::<Timer>::default();
    let hub = registry.hub.clone();
    hub.know("sleeptimer");
    timer.set(&hub, None);
    let (switching, told) = (timer.clone(), hub.clone());
    registry.switched("media", move |on| {
        if !on {
            switching.cancel(&told);
        }
    });
    registry.family("sleeptimer", &["sleeptimer"], move |message| {
        act(&timer, &hub, message)
    });
}

fn act(timer: &Arc<Timer>, hub: &Arc<Hub>, message: &Value) -> Result<Value, String> {
    let minutes = match message["act"].as_str().unwrap_or_default() {
        "sleeptimer.start" => message["minutes"]
            .as_u64()
            .filter(|minutes| (1..=LONGEST).contains(minutes))
            .ok_or("Choose between 1 minute and 8 hours")?,
        "sleeptimer.cancel" => {
            timer.cancel(hub);
            return Ok("The sleep timer is off".into());
        }
        other => return Err(format!("Slate does not know {other}")),
    };
    let turn = timer.turn.fetch_add(1, Ordering::Relaxed) + 1;
    let length = Duration::from_secs(minutes * 60);
    let end = Instant::now() + length;
    timer.set(hub, Some(now_ms() + length.as_millis() as u64));
    let (timer, hub) = (timer.clone(), hub.clone());
    thread::spawn(move || {
        if !timer.wait(turn, end - FADE.min(length)) {
            return;
        }
        audio::prepare();
        if let Err(why) = Speakers::playing().and_then(|mut speakers| {
            wind_down(&mut speakers, FADE.min(length) / STEPS, |pause| {
                timer.wait(turn, Instant::now() + pause)
            })
        }) {
            crate::log::write(&format!("sleep timer: {why}"));
        }
        if timer.turn.load(Ordering::Relaxed) == turn {
            timer.set(&hub, None);
        }
    });
    Ok(format!("Sound stops in {minutes} min").into())
}

trait Sound {
    fn volume(&mut self) -> Result<f32, String>;
    fn set(&mut self, level: f32) -> Result<(), String>;
    fn pause(&mut self) -> Result<(), String>;
}

fn wind_down(
    sound: &mut impl Sound,
    step: Duration,
    mut wait: impl FnMut(Duration) -> bool,
) -> Result<(), String> {
    let original = sound.volume()?;
    let mut set = original;
    let mut ours = true;
    for left in (0..STEPS).rev() {
        if !wait(step) {
            return if ours { sound.set(original) } else { Ok(()) };
        }
        ours = ours && (sound.volume()? - set).abs() <= TOUCHED;
        if ours {
            set = original * left as f32 / STEPS as f32;
            sound.set(set)?;
        }
    }
    let paused = sound.pause();
    if ours {
        wait(Duration::from_secs(1));
        sound.set(original)?;
    }
    paused
}

struct Speakers {
    faded: Vec<(IAudioEndpointVolume, f32)>,
    fraction: f32,
}

impl Speakers {
    fn playing() -> Result<Self, String> {
        let faded = audio::sounding().and_then(|devices| {
            devices
                .iter()
                .map(|device| unsafe {
                    let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
                    let level = endpoint.GetMasterVolumeLevelScalar()?;
                    Ok((endpoint, level))
                })
                .collect::<windows::core::Result<Vec<_>>>()
        });
        Ok(Self {
            faded: faded.map_err(|error| error.message())?,
            fraction: 1.,
        })
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        for (endpoint, level) in &self.faded {
            let restored = unsafe { endpoint.GetMasterVolumeLevelScalar() }.and_then(|now| {
                if (now - level * self.fraction).abs() > TOUCHED {
                    return Ok(());
                }
                unsafe { endpoint.SetMasterVolumeLevelScalar(*level, std::ptr::null()) }
            });
            if let Err(error) = restored {
                crate::log::write(&format!("sleep timer: {}", error.message()));
            }
        }
    }
}

impl Sound for Speakers {
    fn volume(&mut self) -> Result<f32, String> {
        let mut off = 0f32;
        for (endpoint, level) in &self.faded {
            let now = unsafe { endpoint.GetMasterVolumeLevelScalar() }
                .map_err(|error| error.message())?;
            off = off.max((now - level * self.fraction).abs());
        }
        Ok(self.fraction + off)
    }

    fn set(&mut self, fraction: f32) -> Result<(), String> {
        for (endpoint, level) in &self.faded {
            unsafe { endpoint.SetMasterVolumeLevelScalar(level * fraction, std::ptr::null()) }
                .map_err(|error| error.message())?;
        }
        self.fraction = fraction;
        Ok(())
    }

    fn pause(&mut self) -> Result<(), String> {
        let pause = || -> windows::core::Result<()> {
            for session in Manager::RequestAsync()?.join()?.GetSessions()? {
                if session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing {
                    session.TryPauseAsync()?.join()?;
                }
            }
            Ok(())
        };
        pause()
            .map_err(|error| error.message())
            .and(routines::ask(&json!({"act": "radio.stop"})))
            .and(routines::ask(&json!({"act": "sound.stop"})))
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        volume: f32,
        paused_at: Option<f32>,
    }

    impl Sound for Fake {
        fn volume(&mut self) -> Result<f32, String> {
            Ok(self.volume)
        }

        fn set(&mut self, level: f32) -> Result<(), String> {
            self.volume = level;
            Ok(())
        }

        fn pause(&mut self) -> Result<(), String> {
            self.paused_at = Some(self.volume);
            Ok(())
        }
    }

    fn fake() -> Fake {
        Fake {
            volume: 0.6,
            paused_at: None,
        }
    }

    #[test]
    fn the_sound_fades_pauses_and_gets_its_volume_back() {
        let mut sound = fake();
        wind_down(&mut sound, Duration::ZERO, |_| true).unwrap();
        assert_eq!((sound.paused_at, sound.volume), (Some(0.0), 0.6));
    }

    #[test]
    fn cancelling_during_the_fade_gives_the_volume_back_at_once() {
        let mut sound = fake();
        let mut steps = 0;
        wind_down(&mut sound, Duration::ZERO, |_| {
            steps += 1;
            steps < 10
        })
        .unwrap();
        assert_eq!((sound.paused_at, sound.volume), (None, 0.6));
    }
}
