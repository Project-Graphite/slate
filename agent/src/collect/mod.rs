pub mod agents;
pub mod assistants;
pub mod audio;
pub mod batteries;
pub mod bridge;
pub mod calendar;
pub mod clipboard;
pub mod detail;
mod dictation;
pub mod discord;
pub mod docker;
pub mod extrascreen;
pub mod front;
mod gamebar;
pub mod games;
pub mod github;
pub mod graphics;
pub mod house;
pub mod lattice;
pub mod library;
mod listener;
pub mod looks;
pub mod lyrics;
pub mod media;
pub mod monitors;
pub mod network;
pub mod openwindows;
pub mod pad;
pub mod pdh;
pub mod people;
pub mod policy;
pub mod power;
pub mod privacy;
pub mod process;
pub mod processes;
pub mod quotas;
pub mod routines;
pub mod senses;
pub mod sensors;
pub mod shadowplay;
mod sleeptimer;
pub mod sonar;
mod soundevents;
pub mod spotify;
pub mod stagehand;
pub mod startup;
pub mod stats;
pub mod studio;
pub mod transcript;
pub mod voice;
pub mod weather;
pub mod web;

use crate::actions::Actions;
use crate::config::Config;
use crate::hub::Hub;
use crate::local::{BEACON, LATTICE};
use crate::registry::Registry;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

type Run = Box<dyn FnOnce(Arc<Hub>) + Send>;

pub fn register(registry: &mut Registry) {
    calendar::register(registry);
    sensors::register(registry);
    house::register(registry);
    studio::register(registry);
    library::register(registry);
    web::register(registry);
    people::register(registry);
    assistants::register(registry);
    quotas::register(registry);
    routines::register(registry);
    senses::register(registry);
    voice::register(registry);
    pad::register(registry);
    bridge::register(registry);
    stagehand::register(registry);
    dictation::register(registry);
    sleeptimer::register(registry);
    extrascreen::register(registry);
    looks::register(registry);
    registry.service(&games::SERVICE);
}

fn begin(hub: &Arc<Hub>, name: &str, run: Run) {
    let hub = hub.clone();
    thread::Builder::new()
        .name(name.to_owned())
        .stack_size(512 * 1024)
        .spawn(move || run(hub))
        .expect("a collector thread starts");
}

pub fn start(
    hub: &Arc<Hub>,
    config: &Arc<Config>,
    actions: &Arc<Actions>,
    mut waiting: Vec<(&'static str, Run)>,
    always: Vec<(&'static str, Run)>,
) {
    let spawn = |name: &str, run: Run| begin(hub, name, run);
    for (name, run) in always {
        spawn(name, run);
    }
    let ringer = actions.clone();
    spawn("alarms", Box::new(move |hub| pad::run(&hub, &ringer)));
    let (rules, ruled) = (actions.clone(), config.clone());
    spawn(
        "rules",
        Box::new(move |hub| routines::run(&hub, &ruled, rules)),
    );
    let mut lazy = |topic: &'static str, run: Run| waiting.push((topic, run));
    let settings = config.clone();
    lazy(
        "stats",
        Box::new(move |hub| {
            let mut meter = stats::Meter::new(Some(settings));
            hub.collect("stats", Duration::from_millis(500), move || {
                Some(meter.read())
            })
        }),
    );
    lazy(
        "drives",
        Box::new(|hub| hub.collect("drives", Duration::from_secs(30), || Some(stats::drives()))),
    );
    lazy(
        "processes",
        Box::new(|hub| {
            let mut list = processes::List::default();
            hub.collect("processes", Duration::from_secs(1), move || list.read())
        }),
    );
    lazy(
        "cores",
        Box::new(|hub| {
            let mut cores = detail::Cores::default();
            hub.collect("cores", Duration::from_secs(1), move || cores.read())
        }),
    );
    lazy(
        "graphics",
        Box::new(|hub| {
            let mut graphics = graphics::Graphics::default();
            hub.collect("graphics", Duration::from_secs(2), move || graphics.read())
        }),
    );
    lazy(
        "memory",
        Box::new(|hub| hub.collect("memory", Duration::from_secs(2), detail::memory)),
    );
    lazy(
        "adapters",
        Box::new(|hub| {
            let mut adapters = detail::Adapters::default();
            hub.collect("adapters", Duration::from_secs(1), move || adapters.read())
        }),
    );
    lazy(
        "health",
        Box::new(|hub| hub.collect("health", Duration::from_secs(60), || Some(detail::health()))),
    );
    lazy(
        "startup",
        Box::new(|hub| hub.collect("startup", Duration::from_secs(10), || Some(startup::list()))),
    );
    lazy(
        "machine",
        Box::new(|hub| {
            hub.collect("machine", Duration::from_secs(60), || {
                Some(detail::machine())
            })
        }),
    );
    spawn("audio", Box::new(|hub| audio::run(hub)));
    spawn("peaks", Box::new(|hub| audio::run_peaks(&hub)));
    let store = actions.batteries.clone();
    lazy(
        "batteries",
        Box::new(move |hub| {
            let mut shelf = batteries::Shelf::new(store);
            hub.collect("batteries", Duration::from_secs(30), move || {
                Some(shelf.read())
            })
        }),
    );
    let apps = config.clone();
    lazy(
        "agents",
        Box::new(move |hub| BEACON.run(&hub, &apps, "agents", agents::reduce)),
    );
    let apps = config.clone();
    lazy(
        "lattice",
        Box::new(move |hub| LATTICE.run(&hub, &apps, "lattice", lattice::reduce)),
    );
    let quotas = actions.quotas.clone();
    lazy(
        "quotas",
        Box::new(move |hub| hub.collect("quotas", Duration::from_secs(30), || quotas.read())),
    );
    spawn("front", Box::new(|hub| front::run(&hub)));
    let sonar = actions.sonar.clone();
    lazy(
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
    lazy("dockerstats", Box::new(move |hub| stats.run_stats(&hub)));
    let docker = actions.docker.clone();
    lazy("docker", Box::new(move |hub| docker.run(&hub)));
    let github = actions.github.clone();
    lazy("github", Box::new(move |hub| github.run(&hub)));
    let monitors = actions.monitors.clone();
    lazy("monitors", Box::new(move |hub| monitors.run(&hub)));
    let network = actions.network.clone();
    lazy("network", Box::new(move |hub| network.run(&hub)));
    let privacy = actions.privacy.clone();
    spawn("privacy", Box::new(move |hub| privacy.run(&hub)));
    let clipboard = actions.clipboard.clone();
    spawn("clipboard", Box::new(move |hub| clipboard.run(&hub)));
    let games = actions.games.clone();
    spawn("games", Box::new(move |hub| games.run(&hub)));
    let spotify = actions.spotify.clone();
    lazy("spotify", Box::new(move |hub| spotify.run(&hub)));
    let media = actions.media.clone();
    spawn("lyrics", Box::new(move |hub| lyrics::run(&hub, &media)));
    let discord = actions.discord.clone();
    spawn("discord", Box::new(move |_| discord.run()));
    let media = actions.media.clone();
    spawn("media", Box::new(move |hub| media.run(&hub)));
    let config = config.clone();
    lazy(
        "weather",
        Box::new(move |hub| {
            hub.collect("weather", Duration::from_secs(900), move || {
                weather::read(&config)
            })
        }),
    );
    spawn(
        "starter",
        Box::new(move |hub| {
            while !waiting.is_empty() {
                let topics = waiting.iter().map(|(topic, _)| *topic).collect::<Vec<_>>();
                let (topic, run) = waiting.swap_remove(hub.first_watched(&topics));
                begin(&hub, topic, run);
            }
        }),
    );
}
