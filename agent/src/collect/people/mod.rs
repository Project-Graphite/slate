pub mod feeds;
mod gitea;
mod ics;
mod imap;
mod mail;
pub mod mime;
pub mod rest;
mod slack;
mod stars;
mod steam;
mod trello;
pub mod when;
mod workflows;

use crate::hub::Hub;
use crate::icons;
use crate::mods::{Mod, WORK};
use crate::registry::Registry;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

const RARELY: Duration = Duration::from_secs(60);

static MODS: [Mod; 7] = [
    Mod::new(
        WORK,
        "mail",
        mail::SERVICE.name,
        mail::SERVICE.about,
        icons::SEND,
        &["mail"],
        &["mail", "mailtext"],
    )
    .services(&["mail"])
    .needing(1),
    Mod::new(
        WORK,
        "slack",
        slack::SERVICE.name,
        slack::SERVICE.about,
        icons::MESSAGE,
        &["slack"],
        &["slack"],
    )
    .services(&["slack"])
    .needing(1),
    Mod::new(
        WORK,
        "trello",
        trello::SERVICE.name,
        trello::SERVICE.about,
        icons::DASHBOARD,
        &["trello"],
        &["trello", "trellocard"],
    )
    .services(&["trello"])
    .needing(1),
    Mod::new(
        WORK,
        "gitea",
        gitea::SERVICE.name,
        gitea::SERVICE.about,
        icons::PULL,
        &["gitea"],
        &["gitea"],
    )
    .services(&["gitea"])
    .needing(1),
    Mod::new(
        WORK,
        "stars",
        stars::SERVICE.name,
        stars::SERVICE.about,
        icons::STAR,
        &["stars"],
        &[],
    )
    .services(&["stars"])
    .needing(1),
    Mod::new(
        WORK,
        "steam",
        steam::SERVICE.name,
        steam::SERVICE.about,
        icons::GAME,
        &["steam"],
        &["steam", "steammore"],
    )
    .services(&["steam"])
    .needing(1),
    Mod::new(
        WORK,
        "workflows",
        workflows::SERVICE.name,
        workflows::SERVICE.about,
        icons::REFRESH,
        &["workflows"],
        &["workflow"],
    )
    .services(&["workflows"])
    .needing(1),
];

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
    for service in [
        &mail::SERVICE,
        &slack::SERVICE,
        &trello::SERVICE,
        &gitea::SERVICE,
        &stars::SERVICE,
        &steam::SERVICE,
        &feeds::SERVICE,
        &workflows::SERVICE,
    ] {
        registry.service(service);
    }
    for one in &MODS {
        registry.integration(one);
    }
    feeds::start(config.clone());

    let mail = Arc::new(mail::Mail::new(config.clone()));
    let read = mail.clone();
    watched(registry, "mail", RARELY * 2, move || read.state());
    let read = mail.clone();
    registry.family("mailtext", &[], move |message| read.text(message));
    registry.family("mail", &["mail"], move |message| mail.act(message));

    let slack = Arc::new(slack::Slack::new(config.clone()));
    let read = slack.clone();
    watched(registry, "slack", RARELY, move || read.state());
    registry.family("slack", &["slack"], move |message| slack.act(message));

    let held = config.clone();
    watched(registry, "trello", RARELY, move || trello::state(&held));
    let held = config.clone();
    registry.family("trellocard", &[], move |message| {
        trello::card(&held, message)
    });
    let held = config.clone();
    registry.family("trello", &["trello"], move |message| {
        trello::act(&held, message)
    });

    let held = config.clone();
    watched(registry, "gitea", RARELY, move || gitea::state(&held));
    let held = config.clone();
    registry.family("gitea", &["gitea"], move |message| {
        gitea::act(&held, message)
    });

    let stars = stars::Stars::new(config.clone());
    watched(registry, "stars", RARELY, move || stars.state());

    let steam = Arc::new(steam::Steam::new(config.clone()));
    let read = steam.clone();
    watched(registry, "steam", RARELY, move || read.state());
    let read = steam.clone();
    registry.always("steam-friends", move |hub| read.watch(&hub));
    let read = steam.clone();
    registry.family("steammore", &[], move |message| read.more(message));
    registry.family("steam", &["steam"], move |message| steam.act(message));

    let workflows = Arc::new(workflows::Workflows::new(config));
    let read = workflows.clone();
    registry.topic("workflows", move |hub| read.run(&hub));
    registry.family("workflow", &["workflows"], move |message| {
        workflows.act(message)
    });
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
