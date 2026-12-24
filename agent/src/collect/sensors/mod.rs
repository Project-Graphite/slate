pub mod abilities;
mod amd;
pub mod cards;
mod chip;
pub mod cpu;
pub mod helper;
mod nvidia;
mod region;

use crate::collect::routines::in_use;
use crate::registry::Registry;
use std::time::{Duration, Instant};

const USE_CHECK: Duration = Duration::from_secs(5);

pub fn register(registry: &mut Registry) {
    let config = registry.config.clone();
    registry.topic("pc", move |hub| {
        loop {
            hub.wait_watched("pc");
            let used = in_use();
            abilities::publish(&hub, &config, |pc| pc.used = used);
            for _ in 0..12 {
                let since = Instant::now();
                hub.rest("pc", USE_CHECK);
                if since.elapsed() < USE_CHECK || in_use() != used {
                    break;
                }
            }
        }
    });
    let config = registry.config.clone();
    registry.topic("sensors", move |hub| {
        hub.collect("sensors", Duration::from_secs(2), || {
            serde_json::to_value(cpu::read(Some(&config))).ok()
        })
    });
    registry.service(&cpu::LIBRE_HARDWARE_MONITOR);
}
