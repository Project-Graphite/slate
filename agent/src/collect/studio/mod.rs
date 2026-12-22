mod console;
mod devices;
mod obs;
mod player;
mod radio;
mod senders;
mod sounds;
mod spectrum;
mod store;

use crate::collect::audio;
use crate::features::{Feature, SOUND, feature};
use crate::registry::Registry;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

static FEATURES: [Feature; 6] = [
    feature(
        SOUND,
        "obs",
        obs::SERVICE.name,
        obs::SERVICE.about,
        &["obs", "obslevels"],
        &["obs"],
    ),
    feature(
        SOUND,
        "outputs",
        "Sound devices",
        "Every output and microphone, profiles, and lowering music while you talk",
        &["devices", "devicepeaks"],
        &["device"],
    ),
    feature(
        SOUND,
        "spectrum",
        "Spectrum",
        "The sound the PC plays, as moving bars",
        &["spectrum"],
        &[],
    ),
    feature(
        SOUND,
        "console",
        "Voicemeeter",
        "Strips and buses of Voicemeeter",
        &["console", "consolelevels"],
        &["console"],
    ),
    feature(
        SOUND,
        "players",
        "Soundboard and radio",
        "Your own sounds and internet radio, played on the PC",
        &["players"],
        &["sound", "radio"],
    ),
    feature(
        SOUND,
        "senders",
        "MIDI and OSC",
        "Messages to music programs, mixers and lights",
        &["senders"],
        &["midi", "osc"],
    ),
];

fn key(act: &str, with: Value) -> Value {
    json!({"act": act, "with": with})
}

pub fn register(registry: &mut Registry) {
    let config = registry.config.clone();
    for feature in &FEATURES {
        registry.feature(feature);
    }
    let obs = Arc::new(obs::Obs::new(config.clone()));
    let store = Arc::new(store::Store::open(config.folder()));
    let devices = Arc::new(devices::Devices::new(store, obs.clone()));
    let console = Arc::new(console::Console::default());
    let sounds = Arc::new(sounds::Sounds::new(config.clone()));

    for service in [
        &obs::SERVICE,
        &sounds::SOUND,
        &sounds::RADIO,
        &senders::MIDI,
        &senders::OSC,
    ] {
        registry.service(service);
    }

    let own = obs.clone();
    registry.topic("obs", move |hub| own.run(&hub));
    registry.topic("obslevels", |_| {});
    let own = devices.clone();
    registry.topic("devices", move |hub| own.run(&hub));
    registry.topic("devicepeaks", |hub| devices::Devices::run_peaks(&hub));
    registry.topic("spectrum", |hub| spectrum::run(&hub));
    let own = console.clone();
    registry.topic("console", move |hub| own.run(&hub));
    registry.topic("consolelevels", |_| {});
    let own = sounds.clone();
    registry.topic("players", move |hub| own.run(&hub));
    let own = config.clone();
    registry.topic("senders", move |hub| {
        hub.collect("senders", Duration::from_secs(5), || {
            Some(senders::state(&own))
        })
    });
    let own = devices.clone();
    let held = config.clone();
    registry.always("ducking", move |_| own.run_ducking(&held));

    let own = obs.clone();
    registry.family("obs", &[], move |message| own.act(message));
    registry.family("device", &["devices"], move |message| devices.act(message));
    registry.family("console", &["console"], move |message| console.act(message));
    let own = sounds.clone();
    registry.family("sound", &["players"], move |message| own.act(message));
    registry.family("radio", &["players"], move |message| sounds.act(message));
    for name in ["midi", "osc"] {
        let own = config.clone();
        registry.family(name, &[], move |message| {
            audio::prepare();
            senders::act(&own, message)
        });
    }
}
