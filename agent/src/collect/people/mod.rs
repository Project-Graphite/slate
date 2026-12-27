pub mod feeds;
mod ics;
mod local;
mod public;
pub mod rest;
mod steam;
pub mod when;

use crate::collect::games;
use crate::icons;
use crate::mods::{Known, Mod, WORK};
use crate::registry::Registry;
use serde_json::Value;
use std::sync::Arc;

static STEAM: Mod = Mod::new(
    WORK,
    "steam",
    "Steam friends",
    "Who is online and what they play, from Steam on this PC and Steam's public pages",
    icons::GAME,
    &["steam"],
    &["steam", "steammore"],
)
.services(&["steam"])
.checked(steam::health)
.well_known(&Known {
    found: games::steam_found,
    app: "Steam",
    offer: "Your friends and what they play, from Steam on this PC and Steam's public pages",
    signs_in: false,
});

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
    if let Err(why) = steam::bring_told(&config) {
        crate::log::write(&why);
    }

    let steam = Arc::new(steam::Steam::new(config));
    let read = steam.clone();
    registry.topic("steam", move |hub| {
        let mut last = Value::Null;
        loop {
            hub.wait_watched("steam");
            let (found, rest) = read.state();
            hub.publish("steam", &keeping(&mut last, found));
            hub.rest("steam", rest);
        }
    });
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
