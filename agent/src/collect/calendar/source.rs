use crate::collect::program::{Program, that};
use crate::config::Config;
use serde_json::{Value, json};

pub struct Source(&'static Program);

pub fn connected(config: &Config) -> Option<Source> {
    that(config, |manifest| manifest.calendar).map(Source)
}

impl Source {
    pub fn settled(&self) -> u64 {
        self.0.settled()
    }

    pub fn read(&self, from: &str, to: &str) -> Result<Value, String> {
        self.0.ask("range", &json!({"from": from, "to": to}))
    }

    pub fn look(&self, message: &Value) -> Result<Value, String> {
        self.0.ask("look", &json!({"message": message}))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        self.0.ask("act", &json!({"message": message}))
    }
}
