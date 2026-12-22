pub mod abilities;

use crate::registry::Registry;
use std::time::Duration;

pub fn register(registry: &mut Registry) {
    registry.topic("pc", |hub| {
        hub.collect("pc", Duration::from_secs(60), || {
            abilities::publish(&hub, None);
            None
        })
    });
}
