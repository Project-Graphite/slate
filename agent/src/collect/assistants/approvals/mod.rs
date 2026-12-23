mod gate;
mod hooks;
mod install;
mod local;
mod ordered;
mod pipe;
mod settings;

use crate::config::{self, Config};
use crate::registry::Registry;
use gate::Gate;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub use install::{act as window, disconnect};

pub fn register(registry: &mut Registry) {
    let gate = Arc::new(Gate::new(
        registry.hub.clone(),
        registry.config.folder().to_owned(),
    ));
    let served = gate.clone();
    let config = registry.config.clone();
    let folder = registry.config.folder().to_owned();
    registry.switched("approvals", move |on| {
        if !on {
            close(&folder);
        }
    });
    registry.always("approvals-pipe", move |_| {
        let folder = config.folder().to_owned();
        let allowed = config.clone();
        let answer = Arc::new(
            move |agent: &str,
                  input: &Value,
                  caller: &pipe::Caller,
                  reply: &mut dyn FnMut(Option<&Value>) -> bool| {
                if allowed.allows("approvals") {
                    served.hook(agent, input, &|| caller.there(), reply);
                } else {
                    reply(None);
                }
            },
        );
        serve(&config, &folder, answer);
    });
    let watching = gate.clone();
    registry.topic("approvals", move |hub| {
        let mut local = local::Local::default();
        hub.collect("approvals", Duration::from_secs(1), move || {
            local.read(&watching);
            Some(watching.state())
        })
    });
    registry.family("approvals", &["approvals"], move |message| {
        gate.act(message)
    });
}

fn close(folder: &Path) {
    if let Err(error) = pipe::close(folder) {
        crate::log::write(&format!("approvals: {error}"));
    }
}

fn serve(config: &Config, folder: &Path, answer: Arc<pipe::Answer>) {
    close(folder);
    loop {
        config.wait_allowed("approvals");
        if let Err(error) = pipe::serve(folder, answer.clone()) {
            crate::log::write(&format!("approvals are off: {error}"));
            return;
        }
    }
}

fn input() -> Option<Value> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}').trim()).ok()
}

pub fn hook(agent: Option<String>) {
    let (Some(agent), Ok(folder)) = (agent, config::folder()) else {
        return;
    };
    if agent == "ask" {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(request) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let ask = |input: &Value| pipe::ask(&folder, "ask", input);
            if let Some(reply) = tool_server(&request, ask) {
                let _ = writeln!(io::stdout(), "{reply}");
                let _ = io::stdout().flush();
            }
        }
    } else if let Some(out) = input().and_then(|input| pipe::ask(&folder, &agent, &input)) {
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
