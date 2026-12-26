use super::gate::{Card, Decision, Deliver, Gate, SECONDS};
use crate::common::now_ms;
use crate::sessions::opencode::loopback;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use std::{env, fs};
use ureq::Agent;

const PATIENCE: Duration = Duration::from_secs(4);

struct Offer {
    key: String,
    card: Card,
    send: Deliver,
}

#[derive(Default)]
pub struct Local {
    offered: HashSet<String>,
}

impl Local {
    pub fn read(&mut self, gate: &Arc<Gate>) {
        let now = now_ms();
        gate.withdraw(|key, card| !key.is_empty() && card["expires"].as_u64() < Some(now));
        for key in gate.take_failed() {
            self.offered.remove(&key);
        }
        for (agent, read) in [
            ("opencode", opencode as fn() -> Option<Vec<Offer>>),
            ("vibe", vibe),
        ] {
            let mine = format!("{agent}:");
            if !gate.may_ask() {
                gate.withdraw(|key, _| key.starts_with(&mine));
                self.offered.retain(|key| !key.starts_with(&mine));
                continue;
            }
            let Some(offers) = read() else {
                continue;
            };
            let live = offers
                .iter()
                .map(|offer| offer.key.clone())
                .collect::<HashSet<_>>();
            gate.withdraw(|key, _| key.starts_with(&mine) && !live.contains(key));
            self.offered
                .retain(|key| !key.starts_with(&mine) || live.contains(key));
            for offer in offers {
                if self.offered.insert(offer.key.clone()) {
                    gate.offer(offer.key, offer.card, SECONDS, offer.send);
                }
            }
        }
    }
}

#[derive(Clone)]
struct Service {
    agent: Agent,
    url: String,
    authorization: String,
}

impl Service {
    fn get(&self, path: &str) -> Option<Value> {
        self.agent
            .get(format!("{}{path}", self.url))
            .header("Authorization", &self.authorization)
            .call()
            .ok()?
            .body_mut()
            .read_json()
            .ok()
    }

    fn post(&self, path: &str, body: &Value) -> Result<(), String> {
        self.agent
            .post(format!("{}{path}", self.url))
            .header("Authorization", &self.authorization)
            .send_json(body)
            .map(drop)
            .map_err(|error| match error {
                ureq::Error::StatusCode(404 | 409) => {
                    "It was already answered on the PC".to_owned()
                }
                error => format!("OpenCode did not take the answer: {error}"),
            })
    }
}

fn home() -> PathBuf {
    PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default())
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = u32::from(chunk[0]) << 16
            | u32::from(*chunk.get(1).unwrap_or(&0)) << 8
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for place in 0..4 {
            text.push(if place <= chunk.len() {
                char::from(LETTERS[(group >> (18 - 6 * place) & 63) as usize])
            } else {
                '='
            });
        }
    }
    text
}

fn service(file: PathBuf) -> Option<Service> {
    let known = serde_json::from_slice::<Value>(&fs::read(file).ok()?).ok()?;
    let url = known["url"].as_str()?.trim_end_matches('/').to_owned();
    let password = known["password"].as_str()?;
    loopback(&url).then(|| Service {
        agent: Agent::config_builder()
            .timeout_global(Some(PATIENCE))
            .max_redirects(0)
            .user_agent("Slate")
            .build()
            .new_agent(),
        url,
        authorization: format!(
            "Basic {}",
            base64(format!("opencode:{password}").as_bytes())
        ),
    })
}

fn opencode() -> Option<Vec<Offer>> {
    let state =
        env::var_os("XDG_STATE_HOME").map_or_else(|| home().join(r".local\state"), PathBuf::from);
    let found = [Some(state), env::var_os("LOCALAPPDATA").map(PathBuf::from)]
        .into_iter()
        .flatten()
        .find_map(|folder| service(folder.join(r"opencode\service.json")))?;
    offers(&found)
}

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten()
}

fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn offers(service: &Service) -> Option<Vec<Offer>> {
    let sessions = service.get("/api/session")?;
    let mut places = vec![None];
    for directory in
        list(&sessions, "data").filter_map(|session| session["location"]["directory"].as_str())
    {
        if places.len() <= 12 && !places.contains(&Some(directory)) {
            places.push(Some(directory));
        }
    }
    let mut offers: Vec<Offer> = Vec::new();
    let mut seen = HashSet::new();
    for place in places {
        let query = place.map_or_else(String::new, |place| {
            format!("?location%5Bdirectory%5D={}", encoded(place))
        });
        for asked in list(
            &service.get(&format!("/api/permission/request{query}"))?,
            "data",
        ) {
            if seen.insert(asked["id"].to_string()) {
                offers.extend(permission(service, asked, place));
            }
        }
        for asked in list(&service.get(&format!("/api/form{query}"))?, "data") {
            if seen.insert(asked["id"].to_string()) {
                offers.extend(form(service, asked, place));
            }
        }
    }
    Some(offers)
}

fn permission(service: &Service, asked: &Value, place: Option<&str>) -> Option<Offer> {
    let (id, session) = (asked["id"].as_str()?, asked["sessionID"].as_str()?);
    let action = asked["action"].as_str().unwrap_or_default();
    let words = |key: &str| {
        list(asked, key)
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let resources = words("resources");
    let mut card = Card::new(
        "opencode",
        session,
        match action {
            "shell" => "Bash",
            "edit" => "Edit",
            other => other,
        },
        match action {
            "shell" => json!({"command": resources}),
            "edit" | "read" => json!({"file_path": resources}),
            _ => json!({"resources": resources, "message": asked["message"]}),
        },
    );
    card.folder = place.map(str::to_owned);
    let save = words("save");
    card.always =
        (!save.is_empty()).then(|| format!("{}, in this project", save.replace('\n', "; ")));
    let path = format!(
        "/api/session/{}/permission/{}/reply",
        encoded(session),
        encoded(id)
    );
    let service = service.clone();
    Some(Offer {
        key: format!("opencode:{id}"),
        card,
        send: Box::new(move |decision: Decision| {
            let reply = match decision.kind.as_str() {
                "allow" => "once",
                "always" => "always",
                _ => "reject",
            };
            service.post(&path, &json!({"decision": reply}))
        }),
    })
}

fn form(service: &Service, asked: &Value, place: Option<&str>) -> Option<Offer> {
    let (id, session) = (asked["id"].as_str()?, asked["sessionID"].as_str()?);
    let fields = list(asked, "fields").collect::<Vec<_>>();
    if fields.is_empty() {
        return None;
    }
    let mut card = Card::new("opencode", session, "Question", Value::Null);
    card.kind = "question";
    card.folder = place.map(str::to_owned);
    let mut keys = Vec::new();
    for field in fields {
        let key = field["key"].as_str()?.to_owned();
        let text = field["title"]
            .as_str()
            .or_else(|| field["description"].as_str())
            .unwrap_or(&key)
            .to_owned();
        let options = list(field, "options")
            .filter_map(|option| Some((option["value"].as_str()?, option["label"].as_str())))
            .collect::<Vec<_>>();
        let labels = options
            .iter()
            .map(|(value, label)| label.unwrap_or(value))
            .collect::<Vec<_>>();
        card.questions
            .push(json!({"text": text, "options": labels}));
        let values = options
            .iter()
            .map(|(value, label)| (label.unwrap_or(value).to_owned(), (*value).to_owned()))
            .collect::<Vec<_>>();
        keys.push((text, key, values));
    }
    let path = format!(
        "/api/session/{}/form/{}/reply",
        encoded(session),
        encoded(id)
    );
    let service = service.clone();
    Some(Offer {
        key: format!("opencode:{id}"),
        card,
        send: Box::new(move |decision: Decision| {
            if decision.kind != "answer" {
                return Ok(());
            }
            let answer = keys
                .into_iter()
                .filter_map(|(text, key, values)| {
                    let said = decision.answers[&text].as_str()?;
                    let value = values
                        .iter()
                        .find_map(|(label, value)| (label == said).then_some(value.as_str()));
                    Some((key, Value::from(value.unwrap_or(said))))
                })
                .collect::<serde_json::Map<_, _>>();
            service.post(&path, &json!({"answer": answer}))
        }),
    })
}

#[derive(Clone)]
struct Peer {
    port: u16,
    token: String,
    owner: Value,
    account: bool,
}

impl Peer {
    fn ask(&self, mut request: Value) -> io::Result<Value> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let mut stream = TcpStream::connect_timeout(&address, PATIENCE)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        request["token"] = self.token.clone().into();
        request["owner"] = self.owner.clone();
        request["account"] = self.account.into();
        writeln!(stream, "{request}")?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line)?;
        Ok(serde_json::from_str(&line)?)
    }
}

fn owner(folder: &std::path::Path) -> (Value, bool) {
    let cached = fs::read(folder.join("whoami_cache.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|cache| {
            cache
                .as_object()?
                .values()
                .find(|entry| entry.is_object())
                .cloned()
        })
        .unwrap_or_default();
    let account = if cached["account"].is_object() {
        &cached["account"]
    } else {
        &cached
    };
    let pick = |camel: &str, snake: &str| {
        account[camel]
            .as_str()
            .or_else(|| account[snake].as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let user = pick("userId", "user_id");
    (
        json!([
            "cli",
            pick("organizationId", "organization_id"),
            pick("workspaceId", "workspace_id"),
            user
        ]),
        !user.is_empty(),
    )
}

fn vibe() -> Option<Vec<Offer>> {
    let folder = env::var_os("VIBE_HOME").map_or_else(|| home().join(".vibe"), PathBuf::from);
    let (owner, account) = owner(&folder);
    let mut offers = Vec::new();
    let servers = fs::read_dir(folder.join(r"active\app-servers"));
    for file in servers.into_iter().flatten().flatten() {
        let Some(known) = fs::read(file.path())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            continue;
        };
        let (Some(port), Some(token)) = (known["port"].as_u64(), known["token"].as_str()) else {
            continue;
        };
        let peer = Peer {
            port: u16::try_from(port).ok()?,
            token: token.to_owned(),
            owner: owner.clone(),
            account,
        };
        if let Ok(reply) = peer.ask(json!({"method": "pending_callbacks"})) {
            offers.extend(list(&reply, "entries").filter_map(|entry| callback(&peer, entry)));
        }
    }
    Some(offers)
}

fn callback(peer: &Peer, entry: &Value) -> Option<Offer> {
    let named = |value: &Value, camel: &str, snake: &str| {
        value[camel]
            .as_str()
            .or_else(|| value[snake].as_str())
            .map(str::to_owned)
    };
    let session = named(entry, "sessionId", "session_id")?;
    let callback = if entry["callback"].is_object() {
        &entry["callback"]
    } else {
        entry
    };
    let id = named(callback, "callbackId", "callback_id")?;
    let kind = callback["kind"].as_str().unwrap_or("approval").to_owned();
    let detail = if callback["detail"].is_object() {
        &callback["detail"]
    } else {
        callback
    };
    let choices = list(detail, "choices")
        .filter_map(|choice| choice.as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    if choices.is_empty() {
        return None;
    }
    let question = match named(detail, "toolName", "tool_name") {
        Some(tool) => format!("Vibe wants to run {tool}"),
        None => "Vibe has a question".to_owned(),
    };
    let mut card = Card::new("vibe", &session, "Question", Value::Null);
    card.kind = "question";
    card.questions = vec![json!({"text": question, "options": choices})];
    let peer = peer.clone();
    Some(Offer {
        key: format!("vibe:{}:{id}", peer.port),
        card,
        send: Box::new(move |decision: Decision| {
            if decision.kind != "answer" {
                return Ok(());
            }
            let choice = decision.answers[&question].as_str().unwrap_or_default();
            if !choices.iter().any(|known| known == choice) {
                return Err("Pick one of the choices".to_owned());
            }
            let reply = peer
                .ask(json!({"method": "pending_callback_answer", "answer": {
                    "sessionId": session, "callbackId": id, "kind": kind, "output": choice,
                }}))
                .map_err(|error| format!("Vibe did not answer: {error}"))?;
            if reply["answered"] == true {
                Ok(())
            } else {
                Err("It was already answered on the PC".to_owned())
            }
        }),
    })
}
