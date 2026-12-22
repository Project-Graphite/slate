use crate::local::LATTICE;
use serde_json::{Value, json};

pub fn reduce(snapshot: &Value) -> Value {
    let mut state = snapshot.clone();
    state["running"] = json!(true);
    state
}

pub fn act(message: &Value) -> Result<&'static str, String> {
    let (said, request) = match message["act"].as_str() {
        Some("lattice.open") => (
            if message["resume"] == true {
                "Continued in Lattice"
            } else {
                "Open in Lattice"
            },
            json!({"op": "open", "id": message["id"], "resume": message["resume"]}),
        ),
        Some("lattice.start") => (
            "Started in Lattice",
            json!({"op": "start", "agent": message["agent"], "folder": message["folder"]}),
        ),
        _ => return Err("unknown Lattice action".to_owned()),
    };
    LATTICE.ask(&request).map(|()| said)
}
