pub mod feeds;
mod ics;
pub mod rest;
mod steam;
pub mod when;

use crate::collect::games;
use crate::hub::Hub;
use crate::icons;
use crate::mods::{Mod, WORK};
use crate::registry::Registry;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

const RARELY: Duration = Duration::from_secs(60);

static STEAM: Mod = Mod::new(
    WORK,
    "steam",
    steam::SERVICE.name,
    steam::SERVICE.about,
    icons::GAME,
    &["steam"],
    &["steam", "steammore"],
)
.services(&["steam"])
.needing(1)
.well_known(games::steam_found);

fn watched(
    registry: &mut Registry,
    topic: &'static str,
    at_least: Duration,
    read: impl FnMut() -> Value + Send + 'static,
) {
    let mut read = read;
    let mut last = Value::Null;
    registry.topic(topic, move |hub: Arc<Hub>| {
        hub.collect(topic, at_least, move || Some(keeping(&mut last, read())))
    });
}

fn keeping(last: &mut Value, found: Value) -> Value {
    if found["state"] == "error" && last.is_object() {
        last["state"] = "error".into();
        last["error"] = found["error"].clone();
    } else {
        *last = found;
    }
    last.clone()
}

pub fn register(registry: &mut Registry) {
    let config = registry.config.clone();
    for service in [&steam::SERVICE, &feeds::SERVICE] {
        registry.service(service);
    }
    registry.integration(&STEAM);
    feeds::start(config.clone());

    let steam = Arc::new(steam::Steam::new(config));
    let read = steam.clone();
    watched(registry, "steam", RARELY, move || read.state());
    let read = steam.clone();
    registry.always("steam-friends", move |hub| read.watch(&hub));
    let read = steam.clone();
    registry.family("steammore", &[], move |message| read.more(message));
    registry.family("steam", &["steam"], move |message| steam.act(message));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_list_stays_while_its_service_does_not_answer() {
        let mut last = Value::Null;
        keeping(&mut last, json!({"state": "ok", "cards": [1]}));
        assert_eq!(
            keeping(&mut last, json!({"state": "error", "error": "Away"})),
            json!({"state": "error", "error": "Away", "cards": [1]})
        );
        assert_eq!(
            keeping(&mut last, json!({"state": "off"})),
            json!({"state": "off"})
        );
    }
}
