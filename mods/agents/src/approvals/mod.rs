mod gate;
mod hooks;
mod install;
mod local;
mod ordered;
mod pipe;
mod settings;

pub use gate::{Changed, Gate};
pub use install::{Places, apply};

use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Default)]
pub struct Switch(Mutex<bool>, Condvar);

impl Switch {
    pub fn set(&self, on: bool) {
        *self.0.lock().unwrap() = on;
        self.1.notify_all();
    }

    fn wait_on(&self) {
        drop(
            self.1
                .wait_while(self.0.lock().unwrap(), |on| !*on)
                .unwrap(),
        );
    }
}

pub fn close(folder: &Path) {
    if let Err(error) = pipe::close(folder) {
        eprintln!("approvals: {error}");
    }
}

fn serve(switch: &Switch, folder: &Path, answer: Arc<pipe::Answer>) {
    close(folder);
    loop {
        switch.wait_on();
        if let Err(error) = pipe::serve(folder, answer.clone()) {
            eprintln!("approvals are off: {error}");
            return;
        }
    }
}

pub fn start(gate: &Arc<Gate>, switch: &Arc<Switch>, wanted: impl Fn() + Send + 'static) {
    let (served, switch) = (gate.clone(), switch.clone());
    thread::spawn(move || {
        let folder = served.folder.clone();
        let answer = Arc::new(
            move |agent: &str,
                  input: &Value,
                  caller: &pipe::Caller,
                  reply: &mut dyn FnMut(Option<&Value>) -> bool| {
                served.hook(agent, input, &|| caller.there(), reply);
            },
        );
        serve(&switch, &folder, answer);
    });
    let gate = gate.clone();
    thread::spawn(move || {
        let mut local = local::Local::default();
        loop {
            local.read(&gate);
            wanted();
            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn input() -> Option<Value> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}').trim()).ok()
}

pub fn hook(agent: &str, folder: &Path) {
    if agent == "ask" {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(request) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let ask = |input: &Value| pipe::ask(folder, "ask", input);
            if let Some(reply) = tool_server(&request, ask) {
                let _ = writeln!(io::stdout(), "{reply}");
                let _ = io::stdout().flush();
            }
        }
    } else if let Some(out) = input().and_then(|input| pipe::ask(folder, agent, &input)) {
        let _ = write!(io::stdout(), "{out}");
    }
}
fn tool_server(request: &Value, ask: impl Fn(&Value) -> Option<Value>) -> Option<Value> {
    let id = request.get("id")?;
    let result = match request["method"].as_str()? {
        "initialize" => json!({
            "protocolVersion": request["params"]["protocolVersion"],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "slate", "version": env!("CARGO_PKG_VERSION")},
        }),
        "tools/list" => json!({"tools": [{
            "name": "ask_on_tablet",
            "description": "Ask the user one question on their device and wait for the answer. It cannot grant permissions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "question": {"type": "string"},
                    "options": {"type": "array", "items": {"type": "string"}, "maxItems": 6},
                },
                "required": ["question"],
            },
        }]}),
        "tools/call" => {
            json!({"content": [{"type": "text", "text": ask(&request["params"]["arguments"])
            .and_then(|answer| answer.as_str().map(str::to_owned))
            .unwrap_or_else(|| "No answer from the device. Ask in the chat instead.".to_owned())}]})
        }
        "ping" => json!({}),
        other => {
            return Some(
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method {other}")}}),
            );
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

#[cfg(test)]
mod tests;
