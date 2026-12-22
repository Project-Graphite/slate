use crate::config::Config;
use crate::hub::Hub;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

pub struct Network {
    config: Arc<Config>,
}

impl Network {
    pub fn new(config: Arc<Config>) -> Self {
        Self { config }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("network", Duration::from_secs(5), || Some(json!(null)))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        Err(format!("unknown action {}", message["act"]))
    }
}
