pub mod approvals;
mod hermes;
mod models;
mod sessions;

use crate::features::{Feature, WORK, feature};
use crate::registry::Registry;

static FEATURES: [Feature; 3] = [
    feature(
        WORK,
        "approvals",
        "Agent approvals",
        "Answer coding agents from the tablet, without Beacon",
        &["approvals"],
        &["approvals"],
    ),
    feature(
        WORK,
        "models",
        "Local models",
        "What llama-swap, Ollama and LM Studio have loaded",
        &["models"],
        &["models"],
    ),
    feature(
        WORK,
        "hermes",
        hermes::SERVICE.name,
        hermes::SERVICE.about,
        &["hermes"],
        &[],
    ),
];

pub fn register(registry: &mut Registry) {
    for feature in &FEATURES {
        registry.feature(feature);
    }
    sessions::register(registry);
    approvals::register(registry);
    models::register(registry);
    hermes::register(registry);
}
