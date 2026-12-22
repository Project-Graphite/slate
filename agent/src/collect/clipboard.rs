use crate::config::Config;
use crate::hub::Hub;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

pub struct Clipboard {
    config: Arc<Config>,
}

impl Clipboard {
    pub fn new(config: Arc<Config>) -> Self {
        Self { config }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("clipboard", Duration::from_secs(5), || Some(json!(null)))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        Err(format!("unknown action {}", message["act"]))
    }
}
