use super::install::Places;
use crate::beacon::client as beacon;
use crate::common::now_ms;
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
pub const SECONDS: u64 = 90;
const UNWATCHED: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(200);
const EXPIRED: &str = "The request expired before the answer reached the agent";

pub struct Decision {
    pub kind: String,
    pub message: Option<String>,
    pub answers: Value,
}

pub type Deliver = Box<dyn FnOnce(Decision) -> Result<(), String> + Send>;

pub struct Card {
    pub provider: &'static str,
    pub session: String,
    pub kind: &'static str,
    pub tool: String,
    pub input: Value,
    pub folder: Option<String>,
    pub questions: Vec<Value>,
    pub suggestions: Value,
    pub always: Option<String>,
    pub stop: bool,
    pub agent: Value,
}

impl Card {
    pub fn new(provider: &'static str, session: &str, tool: &str, input: Value) -> Self {
        Self {
            provider,
            session: format!("{provider}:{session}"),
            kind: match tool {
                "AskUserQuestion" => "question",
                "ExitPlanMode" => "plan",
                _ => "tool",
            },
            tool: tool.to_owned(),
            input,
            folder: None,
            questions: Vec::new(),
            suggestions: Value::Null,
            always: None,
            stop: false,
            agent: Value::Null,
        }
    }

    fn pending(&self) -> Value {
        json!({
            "tool_name": self.tool,
            "tool_input": self.input,
            "plan": self.input["plan"],
            "cwd": self.folder,
            "permission_suggestions": self.suggestions,
        })
    }

    fn preview(&self) -> Option<String> {
        if self.kind != "tool" {
            return None;
        }
        let text = [
            "command",
            "file_path",
            "notebook_path",
            "url",
            "query",
            "path",
        ]
        .iter()
        .find_map(|key| self.input[key].as_str().map(str::to_owned))
        .or_else(|| (!self.input.is_null()).then(|| self.input.to_string()))?;
        Some(text.chars().take(1_200).collect())
    }
}

struct Pending {
    id: u64,
    key: String,
    card: Value,
    blocks: Vec<Value>,
    send: Deliver,
    input: Value,
    agent: Value,
}

type Watched = Box<dyn Fn() -> bool + Send + Sync>;
pub type Changed = Box<dyn Fn(&[Value]) + Send + Sync>;

pub struct Gate {
    pub folder: PathBuf,
    pub places: Places,
    watched: Watched,
    changed: Changed,
    on: AtomicBool,
    reply: AtomicBool,
    pending: Mutex<(u64, Vec<Pending>)>,
    failed: Mutex<Vec<String>>,
}

impl Gate {
    pub fn new(folder: PathBuf, places: Places, watched: Watched, changed: Changed) -> Self {
        Self {
            folder,
            places,
            watched,
            changed,
            on: AtomicBool::new(false),
            reply: AtomicBool::new(false),
            pending: Mutex::new((now_ms(), Vec::new())),
            failed: Mutex::default(),
        }
    }

    pub fn set(&self, on: bool, reply: bool) {
        self.on.store(on, Ordering::Relaxed);
        self.reply.store(reply, Ordering::Relaxed);
        if !on {
            self.remove(|_| true);
        }
    }

    pub fn replies(&self) -> bool {
        self.reply.load(Ordering::Relaxed)
    }

    pub fn state(&self) -> Value {
        let pending = self.pending.lock().unwrap();
        json!({
            "requests": pending.1.iter().map(|pending| &pending.card).collect::<Vec<_>>(),
        })
    }

    pub fn request(&self, id: u64) -> Option<(Value, Vec<Value>)> {
        let pending = self.pending.lock().unwrap();
        pending
            .1
            .iter()
            .find(|pending| pending.id == id)
            .map(|pending| (pending.card.clone(), pending.blocks.clone()))
    }

    fn publish(&self) {
        let state = self.state();
        (self.changed)(state["requests"].as_array().map_or(&[], Vec::as_slice));
    }

    pub fn may_ask(&self) -> bool {
        self.on.load(Ordering::Relaxed) && (self.watched)()
    }

    pub fn offer(&self, key: String, card: Card, seconds: u64, send: Deliver) -> u64 {
        let pending = card.pending();
        let mut list = self.pending.lock().unwrap();
        list.0 += 1;
        let id = list.0;
        let folder = card.folder.as_deref().unwrap_or_default();
        list.1.push(Pending {
            id,
            key,
            blocks: if card.kind == "tool" || card.kind == "plan" {
                beacon::blocks(&pending)
            } else if let Some(said) = card.input["text"].as_str() {
                vec![json!({"title": "Why", "text": said, "diff": false})]
            } else {
                Vec::new()
            },
            card: json!({
                "id": id,
                "session": card.session,
                "provider": card.provider,
                "kind": card.kind,
                "tool": card.tool,
                "preview": card.preview(),
                "plan": if card.kind == "plan" { card.input["plan"].clone() } else { Value::Null },
                "questions": if card.kind != "question" {
                    Vec::new()
                } else if card.questions.is_empty() {
                    beacon::questions(&pending)
                } else {
                    card.questions.clone()
                },
                "always": card.always,
                "stop": card.stop,
                "folder": (!folder.is_empty()).then_some(folder),
                "created": now_ms(),
                "expires": now_ms() + seconds * 1_000,
            }),
            send,
            input: card.input,
            agent: card.agent,
        });
        drop(list);
        self.publish();
        id
    }

    pub fn withdraw(&self, gone: impl Fn(&str, &Value) -> bool) {
        self.remove(|pending| gone(&pending.key, &pending.card));
    }

    pub fn passed(&self, session: &str, event: &str, input: &Value) {
        self.remove(|pending| {
            let card = &pending.card;
            card["session"] == session
                && pending.agent == input["agent_id"]
                && match event {
                    "PostToolUse" => {
                        card["tool"] == input["tool_name"]
                            && (card["kind"] != "tool" || pending.input == input["tool_input"])
                    }
                    "Stop" => card["kind"] != "reply",
                    _ => true,
                }
        });
    }

    pub fn take_failed(&self) -> Vec<String> {
        std::mem::take(&mut *self.failed.lock().unwrap())
    }

    fn remove(&self, gone: impl Fn(&Pending) -> bool) {
        let mut list = self.pending.lock().unwrap();
        let before = list.1.len();
        list.1.retain(|pending| !gone(pending));
        if list.1.len() != before {
            drop(list);
            self.publish();
        }
    }

    pub fn wait(
        &self,
        card: Card,
        seconds: u64,
        there: &dyn Fn() -> bool,
    ) -> Option<(Decision, Sender<bool>)> {
        let (decided, decisions) = channel();
        let (delivered, delivery) = channel();
        let id = self.offer(
            String::new(),
            card,
            seconds,
            Box::new(move |decision| {
                decided.send(decision).map_err(|_| EXPIRED.to_owned())?;
                match delivery.recv_timeout(Duration::from_secs(5)) {
                    Ok(true) => Ok(()),
                    _ => Err(EXPIRED.to_owned()),
                }
            }),
        );
        let end = Instant::now() + Duration::from_secs(seconds);
        let mut seen = Instant::now();
        let decision = loop {
            match decisions.recv_timeout(STEP) {
                Ok(decision) => break Some(decision),
                Err(RecvTimeoutError::Disconnected) => break None,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if (self.watched)() {
                seen = Instant::now();
            }
            if Instant::now() >= end || !there() || seen.elapsed() > UNWATCHED {
                break None;
            }
        };
        self.withdraw(|_, card| card["id"] == id);
        decision.map(|decision| (decision, delivered))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let gone = "Nothing to answer. It was answered already or it expired";
        let id = message["id"].as_u64().ok_or(gone)?;
        let mut list = self.pending.lock().unwrap();
        let at = list
            .1
            .iter()
            .position(|pending| {
                pending.id == id
                    && (message["session"].is_null()
                        || pending.card["session"] == message["session"])
            })
            .ok_or(gone)?;
        let card = &list.1[at].card;
        match message["act"].as_str() {
            Some("approvals.request") => {
                Ok(json!({"blocks": list.1[at].blocks, "always": card["always"]}))
            }
            Some("approvals.decide") => {
                let kind = message["decision"].as_str().unwrap_or_default();
                let words = message["message"]
                    .as_str()
                    .map(str::trim)
                    .filter(|words| !words.is_empty());
                let reply = card["kind"] == "reply";
                let said = match kind {
                    "allow" if card["kind"] != "question" && !reply => "Allowed".to_owned(),
                    "always" if card["always"].is_string() => format!(
                        "Always allowed: {}",
                        card["always"].as_str().unwrap_or_default()
                    ),
                    "deny" if reply => "Left as finished".to_owned(),
                    "deny"
                        if words.is_some()
                            && card["kind"] == "question"
                            && card["provider"] != "claude"
                            && (card["provider"] == "codex"
                                || card["tool"] == "AskUserQuestion") =>
                    {
                        "Reply sent".to_owned()
                    }
                    "deny" if card["kind"] == "question" && card["provider"] != "claude" => {
                        "Left for the PC".to_owned()
                    }
                    "deny" => "Denied".to_owned(),
                    "stop" if card["stop"] == true => "Denied and stopped".to_owned(),
                    "answer" if reply && words.is_some() => "Reply sent".to_owned(),
                    "answer" if card["kind"] == "question" && message["answers"].is_object() => {
                        "Answer sent".to_owned()
                    }
                    _ => return Err("This request cannot be answered that way".to_owned()),
                };
                let decision = Decision {
                    kind: kind.to_owned(),
                    message: words.map(str::to_owned),
                    answers: message
                        .get("answers")
                        .cloned()
                        .unwrap_or_else(|| Map::new().into()),
                };
                let pending = list.1.remove(at);
                drop(list);
                let sent = (pending.send)(decision);
                if sent.is_err() && !pending.key.is_empty() {
                    self.failed.lock().unwrap().push(pending.key);
                }
                self.publish();
                sent.map(|()| said.into())
            }
            _ => Err("unknown approval action".to_owned()),
        }
    }
}
