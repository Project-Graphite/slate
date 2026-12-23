use crate::collect::quotas::engine::iso_ms;
use crate::config::Config;
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use crate::wait::until_every;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Time::SystemTimeToFileTime;

const PATIENCE: Duration = Duration::from_secs(4);
const EVENTS: Duration = Duration::from_millis(1_500);
const LOAD: Duration = Duration::from_secs(600);
const ANSWER: Duration = Duration::from_secs(12);
const ASKED: Duration = Duration::from_millis(500);
const ACTIVITY: Duration = Duration::from_secs(15);
const PAGE: usize = 999;
const PAGES: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    LlamaSwap,
    Ollama,
    LmStudio,
}

macro_rules! service {
    ($id:literal, $name:literal, $hint:literal, $kind:expr) => {
        Service {
            id: $id,
            name: $name,
            about: "Loaded models, and loading or unloading them from the device",
            group: "Assistants",
            help: "",
            page: "",
            many: false,
            fields: &[
                Field {
                    key: "address",
                    title: "Address",
                    ask: Ask::Text($hint),
                    needed: true,
                },
                Field {
                    key: "key",
                    title: "API key, if it asks for one",
                    ask: Ask::Secret(""),
                    needed: false,
                },
            ],
            topics: &["models"],
            check: |account| Server::from($kind, account).check(),
        }
    };
}

static LLAMA_SWAP: Service = service!(
    "llama-swap",
    "llama-swap",
    "http://127.0.0.1:8080",
    Kind::LlamaSwap
);
static OLLAMA: Service = service!(
    "ollama-server",
    "Ollama on this network",
    "http://127.0.0.1:11434",
    Kind::Ollama
);
static LM_STUDIO: Service = service!(
    "lmstudio",
    "LM Studio",
    "http://127.0.0.1:1234",
    Kind::LmStudio
);
const SERVERS: [(Kind, &Service); 3] = [
    (Kind::LlamaSwap, &LLAMA_SWAP),
    (Kind::Ollama, &OLLAMA),
    (Kind::LmStudio, &LM_STUDIO),
];

struct Server {
    kind: Kind,
    base: String,
    key: Option<String>,
    agent: Agent,
}

#[derive(Default)]
struct Today {
    read: Option<(Instant, String)>,
    value: Value,
}

impl Server {
    fn new(kind: Kind, address: &str, key: Option<String>) -> Self {
        let address = address.trim().trim_end_matches('/');
        Self {
            kind,
            base: if address.contains("://") {
                address.to_owned()
            } else {
                format!("http://{address}")
            },
            key,
            agent: Agent::config_builder()
                .timeout_global(Some(PATIENCE))
                .user_agent("Slate")
                .http_status_as_error(false)
                .build()
                .into(),
        }
    }

    fn from(kind: Kind, account: &Account) -> Self {
        Self::new(kind, account.text("address"), account.secret("key"))
    }

    fn name(&self) -> &'static str {
        match self.kind {
            Kind::LlamaSwap => "llama-swap",
            Kind::Ollama => "Ollama",
            Kind::LmStudio => "LM Studio",
        }
    }

    fn call(
        &self,
        path: &str,
        body: Option<&Value>,
        patience: Duration,
    ) -> Result<(u16, ureq::Body), String> {
        let url = format!("{}{path}", self.base);
        let bearer = self.key.as_ref().map(|key| format!("Bearer {key}"));
        let reply = match body {
            Some(body) => {
                let mut request = self.agent.post(&url);
                if let Some(bearer) = &bearer {
                    request = request.header("Authorization", bearer);
                }
                request
                    .config()
                    .timeout_global(Some(patience))
                    .build()
                    .send_json(body)
            }
            None => {
                let mut request = self.agent.get(&url);
                if let Some(bearer) = &bearer {
                    request = request.header("Authorization", bearer);
                }
                request
                    .config()
                    .timeout_global(Some(patience))
                    .build()
                    .call()
            }
        }
        .map_err(|error| format!("{} did not answer: {error}", self.name()))?;
        Ok((reply.status().as_u16(), reply.into_body()))
    }

    fn accepted(
        &self,
        path: &str,
        body: Option<&Value>,
        patience: Duration,
    ) -> Result<ureq::Body, String> {
        match self.call(path, body, patience)? {
            (200..300, reply) => Ok(reply),
            (401 | 403, _) => Err(format!("{} refused the API key", self.name())),
            (status, _) => Err(format!("{} answered with error {status}", self.name())),
        }
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        self.accepted(path, None, PATIENCE)?
            .read_json()
            .map_err(|error| format!("{} sent nonsense: {error}", self.name()))
    }

    fn models(&self) -> Result<Vec<Value>, String> {
        let list = |from: &Value| from.as_array().cloned().unwrap_or_default();
        let model = |id: &Value, state: &str, note: Option<String>| json!({"id": id, "state": state, "note": note});
        let mut models = match self.kind {
            Kind::LlamaSwap => {
                let running = list(&self.get("/running")?["running"]);
                list(&self.get("/v1/models")?["data"])
                    .iter()
                    .map(|known| {
                        let state = running
                            .iter()
                            .find(|running| running["model"] == known["id"])
                            .map_or("unloaded", |running| match running["state"].as_str() {
                                Some("starting") => "loading",
                                Some("stopping" | "stopped" | "shutdown") => "unloaded",
                                _ => "loaded",
                            });
                        model(&known["id"], state, None)
                    })
                    .collect::<Vec<_>>()
            }
            Kind::Ollama => {
                let loaded = list(&self.get("/api/ps")?["models"]);
                list(&self.get("/api/tags")?["models"])
                    .iter()
                    .map(|known| {
                        let found = loaded.iter().find(|loaded| loaded["name"] == known["name"]);
                        let note = found
                            .and_then(|loaded| loaded["size_vram"].as_u64())
                            .filter(|bytes| *bytes > 0)
                            .map(|bytes| {
                                format!("{:.1} GB on the graphics card", bytes as f64 / 1e9)
                            });
                        model(
                            &known["name"],
                            if found.is_some() {
                                "loaded"
                            } else {
                                "unloaded"
                            },
                            note,
                        )
                    })
                    .collect()
            }
            Kind::LmStudio => list(&self.get("/api/v1/models")?["models"])
                .iter()
                .filter(|known| known["type"] != "embedding")
                .map(|known| {
                    let loaded = !list(&known["loaded_instances"]).is_empty();
                    model(
                        &known["key"],
                        if loaded { "loaded" } else { "unloaded" },
                        None,
                    )
                })
                .collect(),
        };
        models.sort_by_key(|model| {
            (
                model["state"] == "unloaded",
                model["id"].as_str().map(str::to_lowercase),
            )
        });
        Ok(models)
    }

    fn check(&self) -> Result<String, String> {
        let models = self.models()?;
        let loaded = models.iter().filter(|model| model["state"] == "loaded");
        Ok(format!(
            "{} answered: {} models, {} loaded",
            self.name(),
            models.len(),
            loaded.count()
        ))
    }

    fn inflight(&self) -> Option<Vec<Value>> {
        let mut reply = self.accepted("/api/events", None, EVENTS).ok()?;
        BufReader::new(reply.as_reader().take(4 * 1024 * 1024))
            .lines()
            .map_while(Result::ok)
            .find_map(|line| inflight(&line))
    }

    fn today(&self, midnight: u64, start: &str) -> Option<Value> {
        let mut seen = std::collections::HashSet::new();
        let (mut requests, mut input, mut output) = (0_u64, 0, 0);
        let mut newest = None;
        for page in 1..=PAGES {
            let reply = self
                .get(&format!(
                    "/api/metrics/activity?start={start}&limit={PAGE}&page={page}"
                ))
                .ok()?;
            let rows = reply["data"].as_array()?;
            let mut older = rows.is_empty();
            for row in rows {
                if row["id"].as_u64().is_some_and(|id| !seen.insert(id)) {
                    continue;
                }
                if newest.is_none() {
                    newest = Some(row.clone());
                }
                if row["timestamp"]
                    .as_str()
                    .and_then(iso_ms)
                    .is_some_and(|at| at < midnight)
                {
                    older = true;
                    break;
                }
                requests += 1;
                input += row["tokens"]["input_tokens"].as_u64().unwrap_or_default();
                output += row["tokens"]["output_tokens"].as_u64().unwrap_or_default();
            }
            if older
                || reply["total"]
                    .as_u64()
                    .is_some_and(|total| seen.len() as u64 >= total)
            {
                break;
            }
        }
        if newest.is_none() {
            newest = self
                .get("/api/metrics/activity?limit=1&page=1")
                .ok()
                .and_then(|reply| reply["data"].get(0).cloned());
        }
        let newest = newest.unwrap_or_default();
        Some(json!({
            "requests": requests,
            "input": input,
            "output": output,
            "tps": newest["tokens"]["tokens_per_second"].as_f64().filter(|tps| *tps > 0.),
            "last": newest["timestamp"].as_str().and_then(iso_ms),
        }))
    }

    fn state(&self, today: &mut Today) -> Value {
        let mut state = json!({"kind": self.name(), "online": false, "models": [], "inflight": []});
        match self.models() {
            Ok(models) => {
                state["online"] = true.into();
                state["models"] = models.into();
            }
            Err(why) => {
                state["why"] = why.into();
                return state;
            }
        }
        if self.kind == Kind::LlamaSwap {
            state["inflight"] = self.inflight().unwrap_or_default().into();
            if today
                .read
                .as_ref()
                .is_none_or(|(at, base)| at.elapsed() >= ACTIVITY || *base != self.base)
            {
                let (midnight, start) = midnight();
                today.value = self.today(midnight, &start).unwrap_or_default();
                today.read = Some((Instant::now(), self.base.clone()));
            }
            state["today"] = today.value.clone();
        }
        state
    }

    fn state_of(&self, id: &str) -> Result<String, String> {
        self.models()?
            .iter()
            .find(|model| model["id"] == id)
            .and_then(|model| model["state"].as_str().map(str::to_owned))
            .ok_or_else(|| format!("{} has no model called {id}", self.name()))
    }

    fn start(self: Arc<Self>, id: &str) -> Result<String, String> {
        self.state_of(id)?;
        let done = Arc::new(Mutex::new(None));
        let (server, model, said) = (self.clone(), id.to_owned(), done.clone());
        thread::spawn(move || {
            let sent = match server.kind {
                Kind::LlamaSwap => {
                    server.accepted(&format!("/upstream/{}/health", escaped(&model)), None, LOAD)
                }
                Kind::Ollama => server.accepted(
                    "/api/generate",
                    Some(&json!({"model": model, "stream": false})),
                    LOAD,
                ),
                Kind::LmStudio => {
                    server.accepted("/api/v1/models/load", Some(&json!({"model": model})), LOAD)
                }
            };
            *said.lock().unwrap() = Some(sent.map(drop));
        });
        let mut now = String::new();
        until_every(ANSWER, ASKED, || {
            now = self.state_of(id).unwrap_or_default();
            now == "loaded" || matches!(*done.lock().unwrap(), Some(Err(_)))
        });
        if now == "loaded" {
            return Ok(format!("{id} is loaded"));
        }
        if let Some(Err(why)) = done.lock().unwrap().take() {
            return Err(why);
        }
        if now == "loading" || done.lock().unwrap().is_none() {
            Ok(format!("{id} is still loading"))
        } else {
            Err(format!("{id} did not load"))
        }
    }

    fn stop(&self, id: &str) -> Result<String, String> {
        if self.state_of(id)? == "unloaded" {
            return Ok(format!("{id} is not loaded"));
        }
        match self.kind {
            Kind::LlamaSwap => {
                self.accepted(
                    &format!("/api/models/unload/{}", escaped(id)),
                    Some(&json!({})),
                    ANSWER,
                )?;
            }
            Kind::Ollama => {
                self.accepted(
                    "/api/generate",
                    Some(&json!({"model": id, "keep_alive": 0, "stream": false})),
                    ANSWER,
                )?;
            }
            Kind::LmStudio => {
                let known = self.get("/api/v1/models")?;
                let instances = known["models"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|model| model["key"] == id)
                    .filter_map(|model| model["loaded_instances"].as_array())
                    .flatten();
                for instance in instances {
                    self.accepted(
                        "/api/v1/models/unload",
                        Some(&json!({"instance_id": instance["id"]})),
                        ANSWER,
                    )?;
                }
            }
        }
        if until_every(PATIENCE, ASKED, || {
            self.state_of(id).is_ok_and(|state| state == "unloaded")
        }) {
            Ok(format!("{id} is unloaded"))
        } else {
            Err(format!("{id} is still loaded"))
        }
    }
}

fn inflight(line: &str) -> Option<Vec<Value>> {
    let event = serde_json::from_str::<Value>(line.strip_prefix("data:")?.trim()).ok()?;
    if event["type"] != "inflight" {
        return None;
    }
    let data = match event["data"].as_str() {
        Some(text) => serde_json::from_str(text).ok()?,
        None => event["data"].clone(),
    };
    Some(
        data["requests"]
            .as_array()?
            .iter()
            .map(|request| json!({"model": request["model"], "ms": request["elapsed_ms"].as_u64().unwrap_or_default()}))
            .collect(),
    )
}

fn escaped(id: &str) -> String {
    id.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~/:".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn midnight() -> (u64, String) {
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let ticks = |time| {
        let mut file = FILETIME::default();
        unsafe { SystemTimeToFileTime(&time, &mut file) }.expect("Windows gives a real time");
        (i64::from(file.dwHighDateTime) << 32) | i64::from(file.dwLowDateTime)
    };
    let offset = (ticks(local) - ticks(utc) + 300_000_000).div_euclid(600_000_000);
    let since =
        (u64::from(local.wHour) * 3_600 + u64::from(local.wMinute) * 60 + u64::from(local.wSecond))
            * 1_000
            + u64::from(local.wMilliseconds);
    let start = format!(
        "{:04}-{:02}-{:02}T00%3A00%3A00{}{:02}%3A{:02}",
        local.wYear,
        local.wMonth,
        local.wDay,
        if offset < 0 { "-" } else { "%2B" },
        offset.abs() / 60,
        offset.abs() % 60
    );
    (now_ms() - since, start)
}

fn servers(config: &Config) -> Vec<Server> {
    SERVERS
        .iter()
        .filter_map(|(kind, service)| Some(Server::from(*kind, &config.account(service.id)?)))
        .collect()
}

fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let server = servers(config)
        .into_iter()
        .find(|server| message["server"] == server.name())
        .ok_or("That server is no longer set up")?;
    let id = message["model"].as_str().ok_or("a model is needed")?;
    match message["act"].as_str() {
        Some("models.load") => Arc::new(server).start(id),
        Some("models.unload") => server.stop(id),
        _ => Err("unknown models action".to_owned()),
    }
    .map(Value::from)
}

pub fn register(registry: &mut Registry) {
    for (_, service) in SERVERS {
        registry.service(service);
    }
    let config = registry.config.clone();
    registry.topic("models", move |hub| {
        let mut today = Today::default();
        hub.collect("models", Duration::from_secs(3), move || {
            let found = servers(&config)
                .iter()
                .map(|server| server.state(&mut today))
                .collect::<Vec<_>>();
            Some(json!({"servers": found}))
        })
    });
    let config = registry.config.clone();
    registry.family("models", &["models"], move |message| act(&config, message));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    fn serve(mut answer: impl FnMut(&str) -> (u16, String) + Send + 'static) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut reader = BufReader::new(stream.unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    if line == "\r\n" {
                        break;
                    }
                }
                reader.read_exact(&mut vec![0; length]).unwrap();
                let (status, body) = answer(first.rsplit_once(' ').unwrap().0);
                let _ = write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        address
    }

    #[test]
    fn llama_swap_is_read_and_a_model_is_unloaded_and_read_back() {
        let mut loaded = true;
        let address = serve(move |request| {
            match request {
            "GET /running" if loaded => (200, json!({"running": [{"model": "qwen", "state": "ready"}]}).to_string()),
            "GET /running" => (200, json!({"running": []}).to_string()),
            "GET /v1/models" => (200, json!({"data": [{"id": "gemma"}, {"id": "qwen"}]}).to_string()),
            "GET /api/events" => (200, format!("data: {}\n\n", json!({"type": "inflight", "data": json!({"operation": "snapshot", "requests": [{"id": 1, "model": "qwen", "elapsed_ms": 40}]}).to_string()}))),
            "POST /api/models/unload/qwen" => {
                loaded = false;
                (200, "OK".to_owned())
            }
            path if path.starts_with("GET /api/metrics/activity") => (200, json!({"total": 2, "data": [
                {"id": 2, "timestamp": "2090-01-01T10:00:00Z", "tokens": {"input_tokens": 5, "output_tokens": 7, "tokens_per_second": 31.5}},
                {"id": 1, "timestamp": "2000-01-01T10:00:00Z", "tokens": {"input_tokens": 100, "output_tokens": 100}}
            ]}).to_string()),
            _ => (404, String::new()),
        }
        });
        let server = Server::new(Kind::LlamaSwap, &address, None);
        let state = server.state(&mut Today::default());
        assert_eq!(state["models"][0]["id"], "qwen");
        assert_eq!(state["models"][0]["state"], "loaded");
        assert_eq!(state["inflight"][0]["ms"], 40);
        assert_eq!(state["today"]["requests"], 1);
        assert_eq!(state["today"]["output"], 7);
        assert_eq!(state["today"]["tps"], 31.5);
        assert_eq!(server.stop("qwen").unwrap(), "qwen is unloaded");
        assert_eq!(server.stop("gemma").unwrap(), "gemma is not loaded");
        assert_eq!(
            server.stop("nothing").unwrap_err(),
            "llama-swap has no model called nothing"
        );
    }

    #[test]
    fn a_refused_unload_and_a_wrong_key_are_said_plainly() {
        let address = serve(|request| match request {
            "GET /api/ps" => (
                200,
                json!({"models": [{"name": "phi", "size_vram": 2_500_000_000_u64}]}).to_string(),
            ),
            "GET /api/tags" => (200, json!({"models": [{"name": "phi"}]}).to_string()),
            "GET /api/v1/models" => (401, String::new()),
            _ => (500, String::new()),
        });
        let ollama = Server::new(Kind::Ollama, &address, None);
        assert_eq!(
            ollama.models().unwrap()[0]["note"],
            "2.5 GB on the graphics card"
        );
        assert_eq!(
            ollama.stop("phi").unwrap_err(),
            "Ollama answered with error 500"
        );
        assert_eq!(
            Server::new(Kind::LmStudio, &address, None)
                .check()
                .unwrap_err(),
            "LM Studio refused the API key"
        );
    }
}
