use crate::local::LATTICE;
use serde_json::{Value, json};

pub fn reduce(snapshot: &Value) -> Value {
    let mut state = snapshot.clone();
    state["running"] = json!(true);
    state
}

pub fn act(message: &Value) -> Result<(), String> {
    LATTICE.ask(&match message["act"].as_str() {
        Some("lattice.open") => {
            json!({"op": "open", "id": message["id"], "resume": message["resume"]})
        }
        Some("lattice.start") => {
            json!({"op": "start", "agent": message["agent"], "folder": message["folder"]})
        }
        _ => return Err("unknown Lattice action".to_owned()),
    })
}
