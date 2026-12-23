pub mod abilities;
mod amd;
pub mod cards;
mod chip;
pub mod cpu;
pub mod helper;
mod nvidia;
mod region;

use crate::registry::Registry;
use std::time::Duration;

pub fn register(registry: &mut Registry) {
    let config = registry.config.clone();
    registry.topic("pc", move |hub| {
        hub.collect("pc", Duration::from_secs(60), || {
            abilities::publish(&hub, &config, |_| {});
            None
        })
    });
    let config = registry.config.clone();
    registry.topic("sensors", move |hub| {
        hub.collect("sensors", Duration::from_secs(2), || {
            serde_json::to_value(cpu::read(Some(&config))).ok()
        })
    });
    registry.service(&cpu::LIBRE_HARDWARE_MONITOR);
}
