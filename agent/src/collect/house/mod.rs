mod entities;
mod home;
mod web;

use crate::hub::Hub;
use crate::icons;
use crate::mods::{HOME, Mod};
use crate::registry::Registry;
use std::sync::{Arc, Mutex, OnceLock};

type Listener = fn();

static FOLLOWED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());
static HOUSE: OnceLock<(Arc<Hub>, Arc<home::Home>)> = OnceLock::new();

fn followed() -> Vec<String> {
    FOLLOWED.lock().unwrap().clone()
}

fn tell() {
    let listeners = LISTENERS.lock().unwrap().clone();
    for listener in listeners {
        listener();
    }
}

pub fn listen(listener: Listener) {
    LISTENERS.lock().unwrap().push(listener);
}

pub fn follow(entities: Vec<String>) {
    *FOLLOWED.lock().unwrap() = entities;
    if let Some((hub, _)) = HOUSE.get() {
        hub.poke("home");
    }
}

pub fn home_state(entity: &str) -> Option<String> {
    let (_, home) = HOUSE.get()?;
    home.states.lock().unwrap().get(entity).cloned()
}

static MOD: Mod = Mod::new(
    HOME,
    "home",
    "Home Assistant",
    "Your devices and a dashboard",
    icons::HOME,
    &["home"],
    &["ha"],
)
.services(&["homeassistant"])
.needing(1)
.well_known(|| false);

pub fn register(registry: &mut Registry) {
    registry.integration(&MOD);
    let home = Arc::new(home::Home::new(registry.config.clone()));
    registry.service(&home::SERVICE);
    registry.hub.know("home");
    let watching = home.clone();
    registry.always("home", move |hub| watching.run(&hub));
    HOUSE.get_or_init(|| (registry.hub.clone(), home.clone()));
    registry.family("ha", &["home"], move |message| home.answer(message));
}
