pub mod approvals;
mod hermes;
mod models;
pub mod sessions;

use crate::icons;
use crate::mods::{Mod, WORK, approvals_health};
use crate::registry::Registry;
pub use sessions::found;

static MODS: [Mod; 3] = [
    Mod::new(
        WORK,
        "approvals",
        "Agent approvals",
        "Answer coding agents from the device, without Beacon",
        icons::BELL,
        &["approvals"],
        &["approvals"],
    )
    .checked(approvals_health)
    .off_at_first(),
    Mod::new(
        WORK,
        "models",
        "Local models",
        "What llama-swap, Ollama and LM Studio have loaded",
        icons::SPARKLE,
        &["models"],
        &["models"],
    )
    .services(&["llama-swap", "ollama-server", "lmstudio"])
    .needing(3),
    Mod::new(
        WORK,
        "hermes",
        hermes::SERVICE.name,
        hermes::SERVICE.about,
        icons::SPARKLE,
        &["hermes"],
        &[],
    )
    .services(&["hermes"])
    .needing(1),
];

pub fn register(registry: &mut Registry) {
    for one in &MODS {
        registry.integration(one);
    }
    sessions::register(registry);
    approvals::register(registry);
    models::register(registry);
    hermes::register(registry);
}
