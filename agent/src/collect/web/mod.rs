mod address;
mod crypto;
mod feed;
mod fetch;
mod hooks;
mod news;
mod pages;
mod picture;
mod rates;
mod stocks;
mod store;
mod time;
mod websites;
mod xml;

use crate::icons;
use crate::mods::{Mod, WEB};
use crate::registry::Registry;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use hooks::{serve, window};

static MODS: [Mod; 7] = [
    Mod::new(
        WEB,
        "stocks",
        stocks::SERVICE.name,
        stocks::SERVICE.about,
        icons::SLIDERS,
        &["stocks"],
        &["stocks"],
    )
    .services(&["stocks"])
    .needing(1),
    Mod::new(
        WEB,
        "crypto",
        crypto::SERVICE.name,
        crypto::SERVICE.about,
        icons::BOLT,
        &["crypto"],
        &[],
    )
    .services(&["crypto"])
    .needing(1),
    Mod::new(
        WEB,
        "rates",
        rates::SERVICE.name,
        rates::SERVICE.about,
        icons::REFRESH,
        &["rates"],
        &[],
    )
    .services(&["rates"])
    .needing(1),
    Mod::new(
        WEB,
        "news",
        "News",
        "Your feeds, Hacker News and stock forums",
        icons::CLIPBOARD,
        &["news"],
        &["news"],
    )
    .services(&["feed", "hackernews", "guba"])
    .needing(3),
    Mod::new(
        WEB,
        "websites",
        websites::SERVICE.name,
        websites::SERVICE.about,
        icons::LINK,
        &["websites", "websitedown"],
        &["websites"],
    )
    .services(&["website"])
    .needing(1),
    Mod::new(
        WEB,
        "webhooks",
        hooks::SERVICE.name,
        hooks::SERVICE.about,
        icons::SEND,
        &["pushed", "inbox"],
        &["pushed", "inbox"],
    )
    .services(&["webhooks"])
    .checked(hooks::health),
    Mod::new(
        WEB,
        "pages",
        "Web pages and pictures",
        "Pages, pictures and your own widgets",
        icons::IMAGE,
        &[],
        &["webpage", "picture"],
    )
    .services(&["widgets"]),
];

pub fn register(registry: &mut Registry) {
    for one in &MODS {
        registry.integration(one);
    }
    let store = Arc::new(store::Store::open(
        registry.hub.clone(),
        registry.config.folder(),
    ));
    store::register(registry, &store);
    websites::register(registry, &store);
    hooks::register(registry, &store);
    stocks::register(registry);
    crypto::register(registry);
    rates::register(registry);
    news::register(registry);
    picture::register(registry);
    pages::register(registry);
}

struct Kept {
    key: String,
    until: Instant,
    value: Value,
}

impl Kept {
    fn new() -> Self {
        Self {
            key: String::new(),
            until: Instant::now(),
            value: Value::Null,
        }
    }

    fn read(
        &mut self,
        key: String,
        every: Duration,
        get: impl FnOnce() -> Result<Value, String>,
    ) -> Value {
        if key != self.key {
            self.key = key;
            self.until = Instant::now();
            self.value = json!({"setup": true});
        }
        if Instant::now() >= self.until {
            let wait = match get() {
                Ok(value) => {
                    self.value = value;
                    every
                }
                Err(why) => {
                    self.value["why"] = why.into();
                    every.min(Duration::from_secs(60))
                }
            };
            self.until = Instant::now() + wait;
        }
        self.value.clone()
    }
}

fn thin(points: &[f64], most: usize) -> Vec<f64> {
    if points.len() <= most {
        return points.to_vec();
    }
    (0..most)
        .map(|at| points[at * (points.len() - 1) / (most - 1)])
        .collect()
}

#[cfg(test)]
fn scratch(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("slate-web-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_refresh_keeps_what_was_read_and_says_why() {
        let mut kept = Kept::new();
        let hour = Duration::from_secs(3_600);
        let first = kept.read("a".to_owned(), Duration::ZERO, || Ok(json!({"n": 1})));
        assert_eq!(first["n"], 1);
        let failed = kept.read("a".to_owned(), hour, || Err("no".to_owned()));
        assert_eq!(
            (failed["n"].as_u64(), failed["why"].as_str()),
            (Some(1), Some("no"))
        );
        let held = kept.read("a".to_owned(), hour, || panic!("asked too soon"));
        assert_eq!(held, failed);
        let other = kept.read("b".to_owned(), hour, || Err("still".to_owned()));
        assert!(other["n"].is_null());
        assert_eq!(thin(&[1.0, 2.0, 3.0, 4.0, 5.0], 3), [1.0, 3.0, 5.0]);
    }
}
