use crate::hub::Hub;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Default)]
pub struct OpenWindows;

impl OpenWindows {
    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("windows", Duration::from_secs(5), || Some(json!(null)))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        Err(format!("unknown action {}", message["act"]))
    }
}
