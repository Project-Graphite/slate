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
use crate::registry::Registry;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

fn key(act: &str, with: Value) -> Value {
    json!({"act": act, "with": with})
}

pub fn register(registry: &mut Registry) {
    let config = registry.config.clone();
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
    registry.always("ducking", move |_| own.run_ducking());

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
