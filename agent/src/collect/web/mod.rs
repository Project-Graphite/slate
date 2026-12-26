mod address;
mod feed;
mod fetch;
mod news;
mod picture;
mod time;
mod xml;

use crate::icons;
use crate::mods::{Mod, WEB};
use crate::registry::Registry;

static MODS: [Mod; 2] = [
    Mod::new(
        WEB,
        "news",
        "News",
        "Your feeds and Hacker News",
        icons::CLIPBOARD,
        &["news"],
        &["news"],
    )
    .services(&["feed", "hackernews"])
    .needing(2),
    Mod::new(
        WEB,
        "pages",
        "Web pages",
        "A web page by its address",
        icons::LINK,
        &[],
        &["webpage"],
    ),
];

pub fn register(registry: &mut Registry) {
    for one in &MODS {
        registry.integration(one);
    }
    news::register(registry);
}

#[cfg(test)]
fn scratch(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("slate-web-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
