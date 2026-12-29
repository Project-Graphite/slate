pub mod call;
pub mod devices;
mod folder;
mod loudness;
mod obs;
mod player;
mod recycle;
mod sounds;
mod spectrum;
mod starters;
pub mod store;

use crate::actions::Actions;
use crate::icons;
use crate::input::Held;
use crate::mods::{Health, Known, Mod, SOUND};
use crate::registry::Registry;
use serde_json::{Value, json};
use std::sync::Arc;

static MODS: [Mod; 4] = [
    Mod::new(
        SOUND,
        "obs",
        "OBS Studio",
        "Scenes, sound, recording and streaming",
        icons::RECORD,
        &["obs", "obslevels"],
        &["obs"],
    )
    .services(&["obs"])
    .checked(|actions| answers(actions, "obs.check"))
    .well_known(&Known {
        found: obs::found,
        app: "OBS",
        offer: "Control scenes, audio and recording. Slate reads the OBS password from local OBS settings",
        signs_in: false,
    }),
    Mod::new(
        SOUND,
        "outputs",
        "Sound devices",
        "Audio outputs, microphones, profiles and automatic volume reduction while you talk",
        icons::SPEAKER,
        &["devices", "devicepeaks"],
        &["device"],
    ),
    Mod::new(
        SOUND,
        "spectrum",
        "Sound bars",
        "Visualise PC audio in the player and on the always-on display",
        icons::SLIDERS,
        &["spectrum"],
        &[],
    ),
    Mod::new(
        SOUND,
        "players",
        "Soundboard",
        "Your own sounds, played on the PC",
        icons::MUSIC,
        &["players"],
        &["sound"],
    ),
];

fn answers(actions: &Actions, act: &str) -> Health {
    match actions.run(&json!({"act": act}), &mut Held::default()) {
        Ok(_) => Health::Ready("Connected".to_owned()),
        Err(why) => Health::Absent(why),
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
    crate::collect::audio::remembers_in(store.clone());
    let devices = Arc::new(devices::Devices::new(store, obs.clone()));
    let sounds = Arc::new(sounds::Sounds::new(
        config.clone(),
        registry.discord.clone(),
    ));

    registry.service(&obs::SERVICE);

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
    registry.family("sound", &["players"], move |message| sounds.act(message));
}
