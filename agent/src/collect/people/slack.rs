use super::rest::{Api, Body, Reply, query, words};
use super::when;
use crate::apps;
use crate::config::Config;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const SLACK: &str = "https://slack.com/api";
const CONVERSATIONS: usize = 15;
const SHOWN: usize = 30;

pub static SERVICE: Service = Service {
    id: "slack",
    name: "Slack",
    about: "Unread mentions and direct messages",
    group: "Work and people",
    help: "At api.slack.com/apps create an app for your workspace and give it these user token scopes: search:read, users:read, channels:read, groups:read, im:read, mpim:read, channels:history, groups:history, im:history, mpim:history. To do more than read, add chat:write (reply), channels:write, groups:write, im:write, mpim:write (mark read), users.profile:read, users.profile:write (status) and dnd:read, dnd:write (do not disturb). Install it and paste the user token, which starts with xoxp-.",
    page: "https://api.slack.com/apps",
    many: false,
    fields: &[
        Field {
            key: "token",
            title: "User token",
            ask: Ask::Secret("xoxp-"),
            needed: true,
        },
        Field {
            key: "previews",
            title: "Show the text of messages",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &["slack"],
    check: |account| {
        let client = Client::of(account)?;
        let (me, scopes) = client.identity()?;
        if !scopes.contains("search:read") {
            return Err("The token needs the search:read scope".to_owned());
        }
        Ok(format!(
            "Signed in as {}",
            me["user"].as_str().unwrap_or("you")
        ))
    },
};

struct Client {
    api: Api,
    base: String,
    token: String,
}

fn explained(error: &str) -> String {
    match error {
        "invalid_auth" | "not_authed" | "token_revoked" | "token_expired" | "account_inactive" => {
            "Slack did not accept the token. Make a new one and add it in Slate on the PC"
                .to_owned()
        }
        "missing_scope" => "The Slack token lacks a scope for this".to_owned(),
        "ratelimited" => "Slack asked to slow down. Try again in a minute".to_owned(),
        "not_in_channel" => "You are not in that conversation".to_owned(),
        other => format!("Slack refused: {}", other.replace('_', " ")),
    }
}

impl Client {
    fn of(account: &Account) -> Result<Self, String> {
        let token = account
            .secret("token")
            .filter(|token| token.starts_with("xoxp-"))
            .ok_or("Slack needs the user token, the one that starts with xoxp-")?;
        Ok(Self {
            api: Api::new("Slack"),
            base: SLACK.to_owned(),
            token,
        })
    }

    fn reply(&self, method: &str, http: &str, pairs: &[(&str, &str)]) -> Result<Reply, String> {
        let bearer = format!("Bearer {}", self.token);
        let headers = [("Authorization", bearer.as_str())];
        let reply = if http == "GET" {
            let url = format!("{}/{method}?{}", self.base, query(pairs));
            self.api.send("GET", &url, &headers, Body::None)?
        } else {
            let url = format!("{}/{method}", self.base);
            self.api.send("POST", &url, &headers, Body::Form(pairs))?
        };
        match reply.body["ok"].as_bool() {
            Some(true) => Ok(reply),
            _ => Err(explained(
                reply.body["error"].as_str().unwrap_or("unknown_error"),
            )),
        }
    }

    fn get(&self, method: &str, pairs: &[(&str, &str)]) -> Result<Value, String> {
        self.reply(method, "GET", pairs).map(|reply| reply.body)
    }

    fn post(&self, method: &str, pairs: &[(&str, &str)]) -> Result<Value, String> {
        self.reply(method, "POST", pairs).map(|reply| reply.body)
    }

    fn identity(&self) -> Result<(Value, String), String> {
        let reply = self.reply("auth.test", "POST", &[])?;
        let scopes = reply
            .header("x-oauth-scopes")
            .unwrap_or_default()
            .to_owned();
        Ok((reply.body, scopes))
    }
}

#[derive(Debug, PartialEq)]
struct Found {
    channel: String,
    ts: String,
    thread: Option<String>,
    user: String,
    name: String,
    conversation: String,
    text: String,
    direct: bool,
}

fn found(matches: &Value, direct: bool) -> Vec<Found> {
    matches["messages"]["matches"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|message| {
            let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
            let thread = message["permalink"]
                .as_str()
                .and_then(|link| link.split_once("thread_ts="))
                .map(|(_, after)| after.split('&').next().unwrap_or_default().to_owned());
            Some(Found {
                channel: message["channel"]["id"].as_str()?.to_owned(),
                ts: message["ts"].as_str()?.to_owned(),
                thread: thread.filter(|thread| Some(thread.as_str()) != message["ts"].as_str()),
                user: text(&message["user"]),
                name: text(&message["username"]),
                conversation: text(&message["channel"]["name"]),
                text: text(&message["text"]),
                direct: direct
                    || message["channel"]["is_im"] == true
                    || message["channel"]["is_mpim"] == true,
            })
        })
        .collect()
}

fn later(a: &str, b: &str) -> bool {
    a.parse::<f64>().unwrap_or_default() > b.parse::<f64>().unwrap_or_default()
}

fn plain(text: &str, names: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('<') {
        out.push_str(before);
        let Some((inside, after)) = after.split_once('>') else {
            rest = after;
            break;
        };
        let (target, label) = inside.split_once('|').unwrap_or((inside, ""));
        match target.split_at_checked(1) {
            Some(("@", id)) => {
                out.push('@');
                out.push_str(names.get(id).map_or("someone", String::as_str));
            }
            Some(("#", _)) => {
                out.push('#');
                out.push_str(if label.is_empty() { "channel" } else { label });
            }
            Some(("!", special)) => {
                out.push('@');
                out.push_str(if label.is_empty() { special } else { label });
            }
            _ => out.push_str(if label.is_empty() { target } else { label }),
        }
        rest = after;
    }
    out.push_str(rest);
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

#[derive(Default)]
struct Memory {
    token: String,
    me: Value,
    scopes: String,
    names: HashMap<String, String>,
}

pub struct Slack {
    config: Arc<Config>,
    memory: Mutex<Memory>,
}

fn can(scopes: &str) -> Value {
    let has = |scope: &str| scopes.split(',').any(|known| known.trim() == scope);
    json!({
        "reply": has("chat:write"),
        "mark": has("im:write") || has("channels:write"),
        "status": has("users.profile:write"),
        "dnd": has("dnd:write"),
    })
}

impl Slack {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            memory: Mutex::default(),
        }
    }

    fn client(&self) -> Result<(Client, Account), String> {
        let account = self
            .config
            .account("slack")
            .ok_or("Add Slack in Slate on the PC, under Mods")?;
        Ok((Client::of(&account)?, account))
    }

    fn remembered(&self, client: &Client) -> Result<(), String> {
        let mut memory = self.memory.lock().unwrap();
        if memory.token != client.token {
            let (me, scopes) = client.identity()?;
            *memory = Memory {
                token: client.token.clone(),
                me,
                scopes,
                names: HashMap::new(),
            };
        }
        Ok(())
    }

    fn name(&self, client: &Client, user: &str) -> Result<String, String> {
        if let Some(name) = self.memory.lock().unwrap().names.get(user) {
            return Ok(name.clone());
        }
        let found = client.get("users.info", &[("user", user)])?;
        let name = ["display_name", "real_name"]
            .iter()
            .find_map(|key| {
                found["user"]["profile"][*key]
                    .as_str()
                    .filter(|name| !name.is_empty())
            })
            .or_else(|| found["user"]["name"].as_str())
            .unwrap_or("Someone")
            .to_owned();
        self.memory
            .lock()
            .unwrap()
            .names
            .insert(user.to_owned(), name.clone());
        Ok(name)
    }

    pub fn state(&self) -> Value {
        if self.config.account("slack").is_none() {
            return json!({"state": "off"});
        }
        self.client()
            .and_then(|(client, account)| self.read(&client, account.on("previews")))
            .unwrap_or_else(|error| json!({"state": "error", "error": error}))
    }

    fn read(&self, client: &Client, previews: bool) -> Result<Value, String> {
        self.remembered(client)?;
        let (me, scopes, team) = {
            let memory = self.memory.lock().unwrap();
            let text = |key: &str| memory.me[key].as_str().unwrap_or_default().to_owned();
            (text("user_id"), memory.scopes.clone(), text("team"))
        };
        let search = |what: &str| {
            client.get(
                "search.messages",
                &[
                    ("query", what),
                    ("sort", "timestamp"),
                    ("sort_dir", "desc"),
                    ("count", "30"),
                ],
            )
        };
        let mut messages = found(&search("to:me")?, true);
        messages.extend(found(&search(&format!("<@{me}>"))?, false));
        messages.sort_by(|a, b| b.ts.cmp(&a.ts));
        messages.dedup_by(|a, b| a.channel == b.channel && a.ts == b.ts);
        messages.retain(|message| message.user != me);
        let mut marks = HashMap::<(String, Option<String>), String>::new();
        let mut items = Vec::new();
        for message in messages {
            let key = (message.channel.clone(), message.thread.clone());
            if !marks.contains_key(&key) {
                if marks.len() >= CONVERSATIONS {
                    continue;
                }
                let channel = client.get("conversations.info", &[("channel", &message.channel)])?;
                let mut mark = channel["channel"]["last_read"].as_str().map(str::to_owned);
                if let Some(thread) = &message.thread {
                    let parent = client.get(
                        "conversations.replies",
                        &[
                            ("channel", &message.channel),
                            ("ts", thread),
                            ("limit", "1"),
                        ],
                    )?;
                    mark = parent["messages"][0]["last_read"]
                        .as_str()
                        .map(str::to_owned)
                        .or(mark);
                }
                marks.insert(key.clone(), mark.unwrap_or_default());
            }
            if !later(&message.ts, &marks[&key]) || items.len() >= SHOWN {
                continue;
            }
            let from = if message.user.is_empty() {
                message.name.clone()
            } else {
                self.name(client, &message.user)?
            };
            let text = previews.then(|| {
                for part in message.text.split("<@").skip(1) {
                    let id = part.split(['>', '|']).next().unwrap_or_default();
                    if let Err(error) = self.name(client, id) {
                        crate::log::write(&format!("slack: {error}"));
                    }
                }
                plain(&message.text, &self.memory.lock().unwrap().names)
                    .chars()
                    .take(1_000)
                    .collect::<String>()
            });
            items.push(json!({
                "channel": message.channel,
                "ts": message.ts,
                "thread": message.thread,
                "from": from,
                "where": if message.direct { None } else { Some(&message.conversation) },
                "text": text,
                "at": message.ts.split('.').next().and_then(|seconds| seconds.parse().ok()).map(when::iso),
            }));
        }
        let has = |scope: &str| scopes.split(',').any(|known| known.trim() == scope);
        let mut state = json!({"state": "ok", "team": team, "items": items, "can": can(&scopes)});
        if has("users.profile:read") {
            let profile = client.get("users.profile.get", &[])?;
            state["status"] = profile["profile"]["status_text"].clone();
        }
        if has("dnd:read") {
            let dnd = client.get("dnd.info", &[])?;
            state["quietUntil"] = if dnd["snooze_enabled"] == true {
                dnd["snooze_endtime"].as_i64().map(when::iso).into()
            } else {
                Value::Null
            };
        }
        Ok(state)
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let (client, _) = self.client()?;
        self.perform(&client, message).map(Value::from)
    }

    fn perform(&self, client: &Client, message: &Value) -> Result<String, String> {
        let minutes = || {
            message["minutes"]
                .as_u64()
                .filter(|minutes| *minutes <= 10_080)
                .ok_or("minutes is needed")
        };
        match message["act"].as_str().unwrap_or_default() {
            "slack.read" => {
                let (channel, ts) = (words(message, "channel")?, words(message, "ts")?);
                if message["thread"].is_string() {
                    return Err("Slack does not let apps mark a thread as read".to_owned());
                }
                client.post("conversations.mark", &[("channel", channel), ("ts", ts)])?;
                let now = client.get("conversations.info", &[("channel", channel)])?;
                let mark = now["channel"]["last_read"].as_str().unwrap_or_default();
                (!later(ts, mark))
                    .then(|| "Marked as read".to_owned())
                    .ok_or_else(|| "Slack still shows it unread".to_owned())
            }
            "slack.reply" => {
                let channel = words(message, "channel")?;
                let text = words(message, "text")?
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                let mut pairs = vec![("channel", channel), ("text", text.as_str())];
                if let Some(thread) = message["thread"].as_str() {
                    pairs.push(("thread_ts", thread));
                }
                let sent = client.post("chat.postMessage", &pairs)?;
                sent["ts"]
                    .as_str()
                    .map(|_| "Reply sent".to_owned())
                    .ok_or_else(|| "Slack did not send it".to_owned())
            }
            "slack.status" => {
                let text = message["text"].as_str().unwrap_or_default();
                let ends = match message["minutes"].as_u64() {
                    Some(minutes) if minutes > 0 => super::rest::now() + minutes * 60,
                    _ => 0,
                };
                let profile = json!({
                    "status_text": text,
                    "status_emoji": if text.is_empty() { "" } else { ":speech_balloon:" },
                    "status_expiration": ends,
                });
                let saved =
                    client.post("users.profile.set", &[("profile", &profile.to_string())])?;
                (saved["profile"]["status_text"] == text)
                    .then(|| {
                        if text.is_empty() {
                            "Status cleared".to_owned()
                        } else {
                            format!("Status is “{text}”")
                        }
                    })
                    .ok_or_else(|| "Slack did not change your status".to_owned())
            }
            "slack.dnd" => {
                let minutes = minutes()?;
                if minutes == 0 {
                    client.post("dnd.endSnooze", &[])?;
                } else {
                    client.post("dnd.setSnooze", &[("num_minutes", &minutes.to_string())])?;
                }
                let now = client.get("dnd.info", &[])?;
                (now["snooze_enabled"].as_bool().unwrap_or(false) == (minutes > 0))
                    .then(|| {
                        if minutes == 0 {
                            "Slack notifications are on".to_owned()
                        } else {
                            format!("Slack is quiet for {minutes} minutes")
                        }
                    })
                    .ok_or_else(|| "Slack did not change do not disturb".to_owned())
            }
            "slack.open" => {
                self.remembered(client)?;
                let team = self.memory.lock().unwrap().me["team_id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                let channel = words(message, "channel")?;
                if !channel.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return Err("channel does not look right".to_owned());
                }
                apps::execute(&format!("slack://channel?team={team}&id={channel}"))?;
                Ok("Asked Slack on the PC to open it".to_owned())
            }
            other => Err(format!("unknown Slack action {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::rest::fake;
    use super::*;

    fn client(replies: Vec<(u16, &str, String)>) -> (Client, fake::Heard) {
        let (base, heard) = fake::server(replies);
        let client = Client {
            api: Api::new("Slack"),
            base,
            token: "xoxp-test".to_owned(),
        };
        (client, heard)
    }

    #[test]
    fn mentions_read_as_plain_words() {
        let names = HashMap::from([("U1".to_owned(), "Sam".to_owned())]);
        assert_eq!(
            plain(
                "<@U1> see <#C1|general> <https://a.b|here> &amp; <!here>",
                &names
            ),
            "@Sam see #general here & @here"
        );
    }

    #[test]
    fn only_what_is_newer_than_the_read_mark_is_unread() {
        let hit = |ts: &str, channel: &str| json!({"ts": ts, "user": "U2", "username": "kim", "text": "hello", "channel": {"id": channel, "name": "general"}, "permalink": "https://x/p"});
        let ok = |mut body: Value| {
            body["ok"] = true.into();
            body.to_string()
        };
        let (client, heard) = client(vec![
            (
                200,
                "x-oauth-scopes: search:read,chat:write\r\n",
                ok(json!({"user_id": "U1", "team": "T"})),
            ),
            (
                200,
                "",
                ok(json!({"messages": {"matches": [hit("200.1", "D1"), hit("100.1", "D1")]}})),
            ),
            (200, "", ok(json!({"messages": {"matches": []}}))),
            (200, "", ok(json!({"channel": {"last_read": "150.0"}}))),
            (
                200,
                "",
                ok(json!({"user": {"profile": {"display_name": "Kim"}}})),
            ),
        ]);
        let slack = Slack::new(Arc::new(
            Config::at(std::env::temp_dir().join(format!("slate-slack-{}", std::process::id())))
                .unwrap(),
        ));
        let state = slack.read(&client, false).unwrap();
        assert_eq!(state["items"].as_array().unwrap().len(), 1);
        assert_eq!(state["items"][0]["from"], "Kim");
        assert!(state["items"][0]["text"].is_null());
        assert_eq!(state["can"]["reply"], true);
        assert_eq!(state["can"]["mark"], false);
        assert_eq!(heard.lock().unwrap().len(), 5);
        std::fs::remove_dir_all(slack.config.folder()).unwrap();
    }

    #[test]
    fn refusals_are_said_in_plain_words() {
        let (client, heard) = client(vec![(
            200,
            "",
            json!({"ok": false, "error": "missing_scope"}).to_string(),
        )]);
        assert_eq!(
            client
                .post("chat.postMessage", &[("text", "a b")])
                .unwrap_err(),
            "The Slack token lacks a scope for this"
        );
        assert!(heard.lock().unwrap()[0].ends_with("text=a%20b"));
    }
}
