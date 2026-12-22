pub mod agents;
pub mod audio;
pub mod batteries;
pub mod calendar;
pub mod lattice;
pub mod lyrics;
pub mod media;
pub mod processes;
pub mod quotas;
pub mod shadowplay;
pub mod sonar;
pub mod spotify;
pub mod stats;
pub mod weather;

use crate::actions::Actions;
use crate::config::Config;
use crate::hub::Hub;
use crate::local::{BEACON, LATTICE};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub fn start(hub: &Arc<Hub>, config: &Arc<Config>, actions: &Arc<Actions>) {
    let spawn = |name: &str, run: Box<dyn FnOnce(Arc<Hub>) + Send>| {
        let hub = hub.clone();
        thread::Builder::new()
            .name(name.to_owned())
            .stack_size(512 * 1024)
            .spawn(move || run(hub))
            .expect("a collector thread starts");
    };
    spawn(
        "stats",
        Box::new(|hub| {
            let mut meter = stats::Meter::new();
            hub.collect("stats", Duration::from_millis(500), move || {
                Some(meter.read())
            })
        }),
    );
    spawn(
        "drives",
        Box::new(|hub| hub.collect("drives", Duration::from_secs(30), || Some(stats::drives()))),
    );
    spawn(
        "processes",
        Box::new(|hub| {
            let mut list = processes::List::default();
            hub.collect("processes", Duration::from_secs(1), move || list.read())
        }),
    );
    spawn("audio", Box::new(|hub| audio::run(&hub)));
    spawn("peaks", Box::new(|hub| audio::run_peaks(&hub)));
    spawn(
        "batteries",
        Box::new(|hub| {
            let mut shelf = batteries::Shelf::default();
            hub.collect("batteries", Duration::from_secs(30), move || {
                Some(shelf.read())
            })
        }),
    );
    spawn(
        "agents",
        Box::new(|hub| BEACON.run(&hub, "agents", agents::reduce)),
    );
    spawn(
        "lattice",
        Box::new(|hub| LATTICE.run(&hub, "lattice", lattice::reduce)),
    );
    spawn(
        "quotas",
        Box::new(|hub| hub.collect("quotas", Duration::from_secs(30), quotas::read)),
    );
    spawn(
        "calendar",
        Box::new(|hub| hub.collect("calendar", Duration::from_secs(300), calendar::read)),
    );
    let sonar = actions.sonar.clone();
    spawn(
        "sonar",
        Box::new(move |hub| {
            hub.collect("sonar", Duration::from_secs(1), move || Some(sonar.state()))
        }),
    );
    let shadowplay = actions.shadowplay.clone();
    spawn("capture", Box::new(move |hub| shadowplay.run(&hub)));
    let spotify = actions.spotify.clone();
    spawn("spotify", Box::new(move |hub| spotify.run(&hub)));
    let media = actions.media.clone();
    spawn("lyrics", Box::new(move |hub| lyrics::run(&hub, &media)));
    let media = actions.media.clone();
    spawn("media", Box::new(move |hub| media.run(&hub)));
    let config = config.clone();
    spawn(
        "weather",
        Box::new(move |hub| {
            hub.collect("weather", Duration::from_secs(900), move || {
                weather::read(&config)
            })
        }),
    );
}
