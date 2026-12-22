mod broker;
mod entities;
mod home;
mod mqtt;
mod printers;
mod web;

use crate::hub::Hub;
use crate::icons;
use crate::mods::{HOME, Mod};
use crate::registry::Registry;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq)]
pub enum Signal {
    Home {
        entity: String,
        state: String,
    },
    Mqtt {
        name: String,
        topic: String,
        value: String,
    },
}

#[derive(Clone, Default)]
pub struct Followed {
    pub home: Vec<String>,
    pub mqtt: Vec<String>,
}

type Listener = Arc<dyn Fn(&Signal) + Send + Sync>;

static FOLLOWED: Mutex<Followed> = Mutex::new(Followed {
    home: Vec::new(),
    mqtt: Vec::new(),
});
static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());
static HOUSE: OnceLock<(Arc<Hub>, Arc<home::Home>, Arc<broker::Broker>)> = OnceLock::new();

fn followed() -> Followed {
    FOLLOWED.lock().unwrap().clone()
}

fn tell(signal: &Signal) {
    let listeners = LISTENERS.lock().unwrap().clone();
    for listener in listeners {
        listener(signal);
    }
}

#[allow(dead_code)]
pub fn listen(listener: impl Fn(&Signal) + Send + Sync + 'static) {
    LISTENERS.lock().unwrap().push(Arc::new(listener));
}

#[allow(dead_code)]
pub fn follow(entities: Vec<String>, values: Vec<String>) {
    *FOLLOWED.lock().unwrap() = Followed {
        home: entities,
        mqtt: values,
    };
    if let Some((hub, ..)) = HOUSE.get() {
        hub.poke("home");
        hub.poke("mqtt");
    }
}

#[allow(dead_code)]
pub fn home_state(entity: &str) -> Option<String> {
    let (_, home, _) = HOUSE.get()?;
    home.states.lock().unwrap().get(entity).cloned()
}

#[allow(dead_code)]
pub fn mqtt_value(name: &str) -> Option<String> {
    HOUSE.get()?.2.value(name)
}

static MODS: [Mod; 3] = [
    Mod::new(
        HOME,
        "home",
        "Home Assistant",
        "Your devices, a dashboard and Assist",
        icons::HOME,
        &["home"],
        &["ha"],
    )
    .services(&["homeassistant"])
    .needing(1),
    Mod::new(
        HOME,
        "printers",
        "3D printers",
        "Klipper, Bambu Lab and OctoPrint printers",
        icons::PRINTER,
        &["printers"],
        &["printer"],
    )
    .services(&["printer"])
    .needing(1),
    Mod::new(
        HOME,
        "mqtt",
        "MQTT",
        "Values and switches from your broker",
        icons::LINK,
        &["mqtt"],
        &["mqtt"],
    )
    .services(&["mqtt", "mqttvalue", "mqttaction"])
    .needing(1),
];

pub fn register(registry: &mut Registry) {
    MODS.iter().for_each(|one| registry.integration(one));
    let home = Arc::new(home::Home::new(registry.config.clone()));
    let broker = Arc::new(broker::Broker::new(registry.config.clone()));
    let printers = Arc::new(printers::Printers::new(registry.config.clone()));
    for service in [
        &home::SERVICE,
        &printers::SERVICE,
        &broker::BROKER,
        &broker::VALUES,
        &broker::ACTIONS,
    ] {
        registry.service(service);
    }
    registry.hub.know("home");
    registry.hub.know("mqtt");
    let watching = home.clone();
    registry.always("home", move |hub| watching.run(&hub));
    let listening = broker.clone();
    registry.always("mqtt", move |hub| listening.run(&hub));
    let following = printers.clone();
    registry.topic("printers", move |hub| following.run(hub));
    HOUSE.get_or_init(|| (registry.hub.clone(), home.clone(), broker.clone()));
    registry.family("ha", &["home"], move |message| home.answer(message));
    registry.family("mqtt", &["mqtt"], move |message| broker.answer(message));
    registry.family("printer", &["printers"], move |message| {
        printers.answer(message)
    });
}
