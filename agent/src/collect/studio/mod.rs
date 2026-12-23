mod console;
mod devices;
mod obs;
mod player;
mod radio;
mod senders;
mod sounds;
mod spectrum;
mod store;

use crate::actions::Actions;
use crate::collect::audio;
use crate::icons;
use crate::input::Held;
use crate::mods::{Health, Mod, SOUND};
use crate::registry::Registry;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

static MODS: [Mod; 6] = [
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
    .checked(|actions| answers(actions, "obs.check")),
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
        "console",
        "Voicemeeter",
        "Strips and buses of Voicemeeter",
        icons::MIXER,
        &["console", "consolelevels"],
        &["console"],
    )
    .checked(|actions| answers(actions, "console.keys")),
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
    Mod::new(
        SOUND,
        "senders",
        "MIDI and OSC",
        "Messages to music programs, mixers and lights",
        icons::MUSIC,
        &["senders"],
        &["midi", "osc"],
    )
    .services(&["midi", "osc"])
    .needing(2),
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
    registry.switched("obs", move |on| {
        if !on {
            own.leave();
        }
    });
    let own = console.clone();
    registry.switched("console", move |on| {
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
