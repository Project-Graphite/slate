mod devices;
mod obs;
mod player;
mod radio;
mod sounds;
mod spectrum;
pub mod store;

use crate::actions::Actions;
use crate::collect::sensors::abilities;
use crate::icons;
use crate::input::Held;
use crate::mods::{Health, Mod, SOUND};
use crate::registry::Registry;
use serde_json::{Value, json};
use std::sync::Arc;

static MODS: [Mod; 4] = [
    Mod::new(
        SOUND,
        "obs",
        obs::SERVICE.name,
        obs::SERVICE.about,
        icons::RECORD,
        &["obs", "obslevels"],
        &["obs"],
    )
    .services(&["obs"])
    .checked(|actions| answers(actions, "obs.check"))
    .well_known(|| abilities::under("ProgramFiles", r"obs-studio\bin\64bit\obs64.exe")),
    Mod::new(
        SOUND,
        "outputs",
        "Sound devices",
        "Every output and microphone, profiles, and lowering music while you talk",
        icons::SPEAKER,
        &["devices", "devicepeaks"],
        &["device"],
    ),
    Mod::new(
        SOUND,
        "spectrum",
        "Spectrum",
        "The sound the PC plays, as moving bars",
        icons::SLIDERS,
        &["spectrum"],
        &[],
    ),
    Mod::new(
        SOUND,
        "players",
        "Soundboard and radio",
        "Your own sounds and internet radio, played on the PC",
        icons::RADIO,
        &["players"],
        &["sound", "radio"],
    )
    .services(&["sound", "radio"]),
];

fn answers(actions: &Actions, act: &str) -> Health {
    match actions.run(&json!({"act": act}), &mut Held::default()) {
        Ok(_) => Health::Ready("Connected".to_owned()),
        Err(why) => Health::Setup(why),
    }
}

fn key(act: &str, with: Value) -> Value {
    json!({"act": act, "with": with})
}

pub fn register(registry: &mut Registry) {
    let config = registry.config.clone();
    for one in &MODS {
        registry.integration(one);
    }
    let obs = Arc::new(obs::Obs::new(config.clone()));
    let store = Arc::new(store::Store::open(config.folder()));
    crate::collect::audio::lowered_in(store.clone());
    let devices = Arc::new(devices::Devices::new(store, obs.clone()));
    let sounds = Arc::new(sounds::Sounds::new(config.clone()));

    for service in [&obs::SERVICE, &sounds::SOUND, &sounds::RADIO] {
        registry.service(service);
    }

    let own = obs.clone();
    registry.topic("obs", move |hub| own.run(&hub));
    registry.topic("obslevels", |_| {});
    let own = devices.clone();
    registry.topic("devices", move |hub| own.run(&hub));
    registry.topic("devicepeaks", |hub| devices::Devices::run_peaks(&hub));
    registry.topic("spectrum", |hub| spectrum::run(&hub));
    let own = sounds.clone();
    registry.topic("players", move |hub| own.run(&hub));
    let own = devices.clone();
    let held = config.clone();
    registry.always("ducking", move |_| own.run_ducking(&held));

    let own = obs.clone();
    registry.switched("obs", move |on| {
        if !on {
            own.leave();
        }
    });
    let own = sounds.clone();
    registry.switched("players", move |on| {
        if !on {
            own.hush();
        }
    });
    let own = devices.clone();
    registry.switched("outputs", move |on| {
        if !on {
            own.let_go();
        }
    });
    let own = obs.clone();
    registry.family("obs", &[], move |message| own.act(message));
    registry.family("device", &["devices"], move |message| devices.act(message));
    let own = sounds.clone();
    registry.family("sound", &["players"], move |message| own.act(message));
    registry.family("radio", &["players"], move |message| sounds.act(message));
}
