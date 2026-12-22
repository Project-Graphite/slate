pub mod agents;
pub mod audio;
pub mod batteries;
pub mod calendar;
pub mod clipboard;
pub mod detail;
pub mod discord;
pub mod docker;
pub mod front;
pub mod games;
pub mod github;
pub mod graphics;
pub mod lattice;
pub mod lyrics;
pub mod media;
pub mod monitors;
pub mod network;
pub mod openwindows;
pub mod pdh;
pub mod policy;
pub mod power;
pub mod privacy;
pub mod process;
pub mod processes;
pub mod quotas;
pub mod shadowplay;
pub mod sonar;
pub mod spotify;
pub mod startup;
pub mod stats;
pub mod transcript;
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
    spawn(
        "cores",
        Box::new(|hub| {
            let mut cores = detail::Cores::default();
            hub.collect("cores", Duration::from_secs(1), move || cores.read())
        }),
    );
    spawn(
        "graphics",
        Box::new(|hub| {
            let mut graphics = graphics::Graphics::new();
            hub.collect("graphics", Duration::from_secs(2), move || graphics.read())
        }),
    );
    spawn(
        "memory",
        Box::new(|hub| hub.collect("memory", Duration::from_secs(2), detail::memory)),
    );
    spawn(
        "adapters",
        Box::new(|hub| {
            let mut adapters = detail::Adapters::default();
            hub.collect("adapters", Duration::from_secs(1), move || adapters.read())
        }),
    );
    spawn(
        "health",
        Box::new(|hub| hub.collect("health", Duration::from_secs(60), || Some(detail::health()))),
    );
    spawn(
        "startup",
        Box::new(|hub| hub.collect("startup", Duration::from_secs(10), || Some(startup::list()))),
    );
    spawn(
        "machine",
        Box::new(|hub| {
            hub.collect("machine", Duration::from_secs(60), || {
                Some(detail::machine())
            })
        }),
    );
    spawn("audio", Box::new(|hub| audio::run(&hub)));
    spawn("peaks", Box::new(|hub| audio::run_peaks(&hub)));
    let store = actions.batteries.clone();
    spawn(
        "batteries",
        Box::new(move |hub| {
            let mut shelf = batteries::Shelf::new(store);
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
    let quotas = actions.quotas.clone();
    spawn(
        "quotas",
        Box::new(move |hub| hub.collect("quotas", Duration::from_secs(30), || quotas.read())),
    );
    spawn(
        "calendar",
        Box::new(|hub| hub.collect("calendar", Duration::from_secs(300), calendar::read)),
    );
    spawn("front", Box::new(|hub| front::run(&hub)));
    let sonar = actions.sonar.clone();
    spawn(
        "sonar",
        Box::new(move |hub| {
            hub.collect("sonar", Duration::from_secs(1), move || Some(sonar.state()))
        }),
    );
    let shadowplay = actions.shadowplay.clone();
    spawn("capture", Box::new(move |hub| shadowplay.run(&hub)));
    let windows = actions.windows.clone();
    spawn("windows", Box::new(move |hub| windows.run(&hub)));
    let stats = actions.docker.clone();
    spawn("dockerstats", Box::new(move |hub| stats.run_stats(&hub)));
    let docker = actions.docker.clone();
    spawn("docker", Box::new(move |hub| docker.run(&hub)));
    let github = actions.github.clone();
    spawn("github", Box::new(move |hub| github.run(&hub)));
    let monitors = actions.monitors.clone();
    spawn("monitors", Box::new(move |hub| monitors.run(&hub)));
    let network = actions.network.clone();
    spawn("network", Box::new(move |hub| network.run(&hub)));
    let privacy = actions.privacy.clone();
    spawn("privacy", Box::new(move |hub| privacy.run(&hub)));
    let clipboard = actions.clipboard.clone();
    spawn("clipboard", Box::new(move |hub| clipboard.run(&hub)));
    let games = actions.games.clone();
    spawn("games", Box::new(move |hub| games.run(&hub)));
    let spotify = actions.spotify.clone();
    spawn("spotify", Box::new(move |hub| spotify.run(&hub)));
    let media = actions.media.clone();
    spawn("lyrics", Box::new(move |hub| lyrics::run(&hub, &media)));
    let discord = actions.discord.clone();
    spawn("discord", Box::new(move |_| discord.run()));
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
