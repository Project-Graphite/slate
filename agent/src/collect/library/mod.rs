mod photos;
pub mod picture;
pub mod spotify_web;

use crate::collect::consent;
use crate::icons;
use crate::mods::{HOME, Mod};
use crate::registry::Registry;
use crate::services::Account;
use serde_json::Value;
use std::sync::LazyLock;
use std::thread;
use std::time::Duration;

static PHOTOS: Mod = Mod::new(
    HOME,
    "photos",
    photos::SERVICE.name,
    photos::SERVICE.about,
    icons::IMAGE,
    &[],
    &["photos"],
)
.services(&["photos"])
.needing(1);

pub fn register(registry: &mut Registry) {
    registry.integration(&PHOTOS);
    registry.switched("spotify", |on| {
        if !on {
            consent::abandon();
        }
    });
    photos::register(registry);
    registry.service(&spotify_web::SERVICE);
}

fn agent() -> ureq::Agent {
    static SHARED: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .max_redirects(0)
            .user_agent("Slate")
            .build()
            .into()
    });
    SHARED.clone()
}

fn said(server: &str, error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(401 | 403) => format!("{server} refused the sign-in"),
        ureq::Error::StatusCode(code) => format!("{server} answered {code}"),
        _ => format!("{server} did not answer"),
    }
}

fn web_address(account: &Account, key: &str) -> Result<String, String> {
    let address = account.text(key).trim_end_matches('/');
    let lower = address.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://"))
        || address.contains(['@', '?', '#', ' '])
    {
        return Err(
            "Use an address that starts with http:// or https://, without a name or password in it"
                .to_owned(),
        );
    }
    Ok(address.to_owned())
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn identifier<'a>(message: &'a Value, key: &str) -> Result<&'a str, String> {
    message[key]
        .as_str()
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 128
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        })
        .ok_or_else(|| "That is not something Slate listed".to_owned())
}

fn in_background(name: &str, work: impl FnOnce() + Send + 'static) {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .expect("a thread starts");
}
