use super::mqtt::{Client, Options, Publication, Wire, matches};
use super::web::{self, Address};
use super::{followed, tell};
use crate::config::Config;
use crate::hub::Hub;
use crate::server::{computer_name, now_ms};
use crate::services::{Account, Ask, Field, Service};
use crate::wait::until;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TOPIC: &str = "mqtt";
const LARGEST_VALUE: usize = 64 * 1024;
const READ_BACK: Duration = Duration::from_secs(3);
const IDLE: Duration = Duration::from_secs(10);
const SETUP: &str = "Add your MQTT broker in Slate on the PC, under Mods";

pub static BROKER: Service = Service {
    id: "mqtt",
    name: "MQTT broker",
    about: "Mosquitto, Zigbee2MQTT or any other MQTT 3.1.1 broker",
    group: "Home",
    help: "The port is 1883, or 8883 with TLS. Add values and actions under their own entries",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "address",
            title: "the address",
            ask: Ask::Text("192.168.1.10"),
            needed: true,
        },
        Field {
            key: "port",
            title: "the port",
            ask: Ask::Text("1883, or 8883 with TLS"),
            needed: false,
        },
        Field {
            key: "tls",
            title: "Use TLS",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "websocket",
            title: "Connect over WebSocket",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "path",
            title: "the WebSocket path",
            ask: Ask::Text("/mqtt"),
            needed: false,
        },
        Field {
            key: "user",
            title: "the user name",
            ask: Ask::Text(""),
            needed: false,
        },
        Field {
            key: "password",
            title: "the password",
            ask: Ask::Secret(""),
            needed: false,
        },
        Field {
            key: "fingerprint",
            title: "the certificate fingerprint",
            ask: Ask::Text("SHA-256, only to insist on one certificate"),
            needed: false,
        },
        Field {
            key: "client",
            title: "the client ID",
            ask: Ask::Text("slate-computer name"),
            needed: false,
        },
        Field {
            key: "keepalive",
            title: "the keep alive in seconds",
            ask: Ask::Text("60"),
            needed: false,
        },
        Field {
            key: "session",
            title: "Keep the session on the broker",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "willtopic",
            title: "the last will topic",
            ask: Ask::Text("Published by the broker if the PC disappears"),
            needed: false,
        },
        Field {
            key: "willmessage",
            title: "the last will message",
            ask: Ask::Text("offline"),
            needed: false,
        },
        Field {
            key: "willretain",
            title: "Retain the last will",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "willqos",
            title: "Last will delivery",
            ask: Ask::Pick(deliveries),
            needed: false,
        },
        Field {
            key: "stay",
            title: "Stay connected when nothing shows it",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &[TOPIC],
    check: |account| {
        connect(account, "-test")?.disconnect()?;
        Ok("The broker accepted the connection".to_owned())
    },
};

pub static VALUES: Service = Service {
    id: "mqttvalue",
    name: "MQTT value",
    about: "A value to show, read from a topic",
    group: "Home",
    help: "In the topic, + stands for one level and # for everything below",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "the name",
            ask: Ask::Text("Hall temperature"),
            needed: true,
        },
        Field {
            key: "topic",
            title: "the topic",
            ask: Ask::Text("home/hall/climate"),
            needed: true,
        },
        Field {
            key: "field",
            title: "the JSON field",
            ask: Ask::Text("temperature, or list.0. Empty for the whole message"),
            needed: false,
        },
        Field {
            key: "unit",
            title: "the unit",
            ask: Ask::Text("°C"),
            needed: false,
        },
    ],
    topics: &[TOPIC],
    check: |account| filter(account.text("topic")).map(|()| "Saved".to_owned()),
};

pub static ACTIONS: Service = Service {
    id: "mqttaction",
    name: "MQTT action",
    about: "A button, switch or slider that publishes a message",
    group: "Home",
    help: "A slider puts its number where the message says {value}",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "the name",
            ask: Ask::Text("Desk lamp"),
            needed: true,
        },
        Field {
            key: "kind",
            title: "Kind",
            ask: Ask::Pick(kinds),
            needed: true,
        },
        Field {
            key: "topic",
            title: "the topic to publish to",
            ask: Ask::Text("home/desk/set"),
            needed: true,
        },
        Field {
            key: "message",
            title: "the message",
            ask: Ask::Text("ON, or {\"brightness\":{value}}"),
            needed: true,
        },
        Field {
            key: "off",
            title: "the off message of a switch",
            ask: Ask::Text("OFF"),
            needed: false,
        },
        Field {
            key: "state",
            title: "the state topic",
            ask: Ask::Text("home/desk"),
            needed: false,
        },
        Field {
            key: "field",
            title: "the JSON field of the state",
            ask: Ask::Text("state"),
            needed: false,
        },
        Field {
            key: "min",
            title: "the lowest value of a slider",
            ask: Ask::Text("0"),
            needed: false,
        },
        Field {
            key: "max",
            title: "the highest value of a slider",
            ask: Ask::Text("100"),
            needed: false,
        },
        Field {
            key: "step",
            title: "the step of a slider",
            ask: Ask::Text("1"),
            needed: false,
        },
        Field {
            key: "qos",
            title: "Delivery",
            ask: Ask::Pick(deliveries),
            needed: false,
        },
        Field {
            key: "retain",
            title: "Retain the message on the broker",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "tap",
            title: "Send on a tap, without holding",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &[TOPIC],
    check: |account| {
        let topic = account.text("topic");
        if topic.contains(['+', '#']) || topic.starts_with('$') {
            return Err("A message cannot be published to that topic".to_owned());
        }
        match account.text("kind") {
            "slider" if !account.text("message").contains("{value}") => {
                Err("A slider needs {value} in its message".to_owned())
            }
            "toggle" if account.text("off").is_empty() || account.text("state").is_empty() => {
                Err("A switch needs an off message and a state topic".to_owned())
            }
            "slider" => range(account).map(|_| "Saved".to_owned()),
            _ => Ok("Saved".to_owned()),
        }
    },
};

fn kinds() -> Vec<(String, String)> {
    [
        ("button", "Button"),
        ("toggle", "Switch"),
        ("slider", "Slider"),
    ]
    .map(|(value, name)| (value.to_owned(), name.to_owned()))
    .into()
}

fn deliveries() -> Vec<(String, String)> {
    [("0", "Once, without a receipt"), ("1", "With a receipt")]
        .map(|(value, name)| (value.to_owned(), name.to_owned()))
        .into()
}

fn filter(topic: &str) -> Result<(), String> {
    let parts = topic.split('/').collect::<Vec<_>>();
    let valid = !topic.is_empty()
        && !topic.starts_with("$share/")
        && parts.iter().enumerate().all(|(at, part)| match *part {
            "#" => at + 1 == parts.len(),
            "+" => true,
            other => !other.contains(['+', '#']),
        });
    valid
        .then_some(())
        .ok_or_else(|| "That topic is not valid".to_owned())
}

fn range(action: &Account) -> Result<(f64, f64, f64), String> {
    let read = |key: &str, usual: f64| match action.text(key) {
        "" => Ok(usual),
        text => text
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .ok_or_else(|| "The slider range has to be numbers".to_owned()),
    };
    let (low, high, step) = (read("min", 0.0)?, read("max", 100.0)?, read("step", 1.0)?);
    if low < high && step > 0.0 {
        Ok((low, high, step))
    } else {
        Err("The lowest value has to be under the highest, with a step above zero".to_owned())
    }
}

fn connect(account: &Account, suffix: &str) -> Result<Client, String> {
    let secure = account.on("tls");
    let socket = account.on("websocket");
    let port = match account.text("port") {
        "" => match (socket, secure) {
            (false, false) => 1883,
            (false, true) => 8883,
            (true, false) => 80,
            (true, true) => 443,
        },
        text => text.parse().map_err(|_| "The port has to be a number")?,
    };
    let host = account.text("address");
    if host.is_empty() || host.contains(['/', ' ', '@']) {
        return Err("The address has to be a host name or an IP address".to_owned());
    }
    let address = Address {
        secure,
        host: host.trim_matches(['[', ']']).to_owned(),
        port,
        base: String::new(),
    };
    let line = web::open(account, &address, account.text("fingerprint"))?;
    let wire = if socket {
        let path = match account.text("path") {
            "" => "mqtt",
            path => path.trim_start_matches('/'),
        };
        Wire::Socket(Box::new(
            crate::socket::Socket::greet(
                line,
                &address.place(),
                path,
                &[("Sec-WebSocket-Protocol", "mqtt"), ("User-Agent", "Slate")],
            )
            .map_err(|error| web::why(&error))?,
        ))
    } else {
        Wire::Stream(Box::new(line))
    };
    let id = match account.text("client") {
        "" => format!("slate-{}", computer_name()),
        id => id.to_owned(),
    };
    Client::connect(
        wire,
        &Options {
            client: format!("{id}{suffix}"),
            user: account.text("user").to_owned(),
            password: account.secret("password"),
            keep_alive: account
                .text("keepalive")
                .parse()
                .unwrap_or(60)
                .clamp(5, 600),
            clean: !account.on("session"),
            will: (!account.text("willtopic").is_empty()).then(|| Publication {
                topic: account.text("willtopic").to_owned(),
                payload: account.text("willmessage").as_bytes().to_vec(),
                qos: u8::from(account.text("willqos") == "1"),
                retain: account.on("willretain"),
            }),
        },
    )
}

pub fn extract(payload: &[u8], field: &str) -> Option<String> {
    if payload.is_empty() || payload.len() > LARGEST_VALUE {
        return None;
    }
    let text = std::str::from_utf8(payload).ok()?.trim();
    if field.is_empty() {
        return Some(text.to_owned());
    }
    let whole = serde_json::from_str::<Value>(text).ok()?;
    let mut found = &whole;
    for part in field.split('.') {
        found = match found {
            Value::Array(items) => items.get(part.parse::<usize>().ok()?)?,
            other => other.get(part)?,
        };
    }
    Some(match found {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    })
}

fn lit(action: &Account, state: &str) -> bool {
    if state == action.text("message") {
        return true;
    }
    state != action.text("off")
        && !state.is_empty()
        && !["0", "false", "off", "no"].contains(&state.to_ascii_lowercase().as_str())
}

pub fn outgoing(
    action: &Account,
    state: Option<&str>,
    message: &Value,
) -> Result<Publication, String> {
    let name = action.text("name");
    if !action.on("tap") && message["held"] != true {
        return Err(format!("Hold to send {name}"));
    }
    let payload = match action.text("kind") {
        "toggle" => {
            let state =
                state.ok_or_else(|| format!("Slate does not know the state of {name} yet"))?;
            let on = message["on"].as_bool().unwrap_or(!lit(action, state));
            action.text(if on { "message" } else { "off" }).to_owned()
        }
        "slider" => {
            let (low, high, step) = range(action)?;
            let wanted = message["value"].as_f64().ok_or("A number is needed")?;
            let stepped = low + ((wanted.clamp(low, high) - low) / step).round() * step;
            let clean = (stepped.min(high) * 1e6).round() / 1e6;
            action
                .text("message")
                .replace("{value}", &clean.to_string())
        }
        _ => action.text("message").to_owned(),
    };
    let topic = action.text("topic");
    if topic.is_empty() || topic.contains(['+', '#']) || topic.starts_with('$') {
        return Err("A message cannot be published to that topic".to_owned());
    }
    Ok(Publication {
        topic: topic.to_owned(),
        payload: payload.into_bytes(),
        qos: u8::from(action.text("qos") == "1"),
        retain: action.on("retain"),
    })
}

type Outbox = (Publication, Sender<Result<(), String>>);

#[derive(Default)]
struct Seen {
    values: HashMap<String, (String, u64)>,
    last: Option<u64>,
    send: Option<Sender<Outbox>>,
}

pub struct Broker {
    config: Arc<Config>,
    seen: Mutex<Seen>,
}

impl Broker {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            seen: Mutex::default(),
        }
    }

    fn stays(&self) -> bool {
        self.config
            .account(BROKER.id)
            .is_some_and(|account| account.on("stay"))
    }

    fn needed(&self, hub: &Hub) -> bool {
        self.config.allows("mqtt")
            && (hub.watched(TOPIC) || !followed().mqtt.is_empty() || self.stays())
    }

    pub fn value(&self, name: &str) -> Option<String> {
        let id = self
            .config
            .accounts(VALUES.id)
            .into_iter()
            .find(|value| value.text("name") == name || value.text("topic") == name)?
            .id;
        Some(self.seen.lock().unwrap().values.get(&id)?.0.clone())
    }

    fn signature(&self) -> String {
        let mut signature = String::new();
        for service in [&BROKER, &VALUES, &ACTIONS] {
            for account in self.config.accounts(service.id) {
                signature.push_str(&account.id);
                for field in service.fields {
                    signature.push_str(account.text(field.key));
                    signature.push('\n');
                }
            }
        }
        if let Some(password) = self
            .config
            .account(BROKER.id)
            .and_then(|account| account.secret("password"))
        {
            signature.push_str(&password);
        }
        signature
    }

    fn picture(&self, state: &str, why: &str) -> Value {
        let seen = self.seen.lock().unwrap();
        let values = self
            .config
            .accounts(VALUES.id)
            .iter()
            .map(|value| {
                let found = seen.values.get(&value.id);
                json!({
                    "id": value.id,
                    "name": value.text("name"),
                    "unit": value.text("unit"),
                    "value": found.map(|found| found.0.chars().take(200).collect::<String>()),
                    "at": found.map(|found| found.1),
                })
            })
            .collect::<Vec<_>>();
        let actions = self
            .config
            .accounts(ACTIONS.id)
            .iter()
            .map(|action| {
                let now = seen.values.get(&action.id).map(|found| found.0.as_str());
                let range = range(action).unwrap_or((0.0, 100.0, 1.0));
                json!({
                    "id": action.id,
                    "name": action.text("name"),
                    "kind": action.text("kind"),
                    "on": now.filter(|_| action.text("kind") == "toggle").map(|now| lit(action, now)),
                    "value": now.and_then(|now| now.parse::<f64>().ok()),
                    "min": range.0,
                    "max": range.1,
                    "step": range.2,
                    "tap": action.on("tap"),
                })
            })
            .collect::<Vec<_>>();
        json!({"state": state, "why": why, "last": seen.last, "values": values, "actions": actions})
    }

    fn take(&self, message: &Publication, rows: &[(Account, bool)]) -> bool {
        let at = now_ms();
        let mut changed = false;
        for (row, is_value) in rows {
            let topic = row.text(if *is_value { "topic" } else { "state" });
            if topic.is_empty() || !matches(topic, &message.topic) {
                continue;
            }
            let Some(value) = extract(&message.payload, row.text("field")) else {
                continue;
            };
            let new = self
                .seen
                .lock()
                .unwrap()
                .values
                .insert(row.id.clone(), (value.clone(), at));
            changed = true;
            if *is_value
                && new.is_none_or(|old| old.0 != value)
                && followed()
                    .mqtt
                    .iter()
                    .any(|wanted| wanted == row.text("name") || wanted == topic)
            {
                tell();
            }
        }
        self.seen.lock().unwrap().last = Some(at);
        changed
    }

    fn listen(&self, hub: &Hub, inbox: &Receiver<Outbox>) -> Result<(), String> {
        let signature = self.signature();
        let account = self.config.account(BROKER.id).ok_or(SETUP)?;
        let mut client = connect(&account, "")?;
        let rows = self
            .config
            .accounts(VALUES.id)
            .into_iter()
            .map(|row| (row, true))
            .chain(
                self.config
                    .accounts(ACTIONS.id)
                    .into_iter()
                    .map(|row| (row, false)),
            )
            .collect::<Vec<_>>();
        let mut topics = rows
            .iter()
            .map(|(row, is_value)| {
                row.text(if *is_value { "topic" } else { "state" })
                    .to_owned()
            })
            .filter(|topic| filter(topic).is_ok())
            .collect::<Vec<_>>();
        topics.sort();
        topics.dedup();
        let why = client.subscribe(&topics).err().unwrap_or_default();
        let mut dirty = true;
        let mut published = Instant::now() - Duration::from_secs(1);
        let mut checked = Instant::now();
        loop {
            if !self.config.allows("mqtt") {
                self.seen.lock().unwrap().values.clear();
                return client.disconnect();
            }
            while let Ok((message, answer)) = inbox.try_recv() {
                let done = client.publish(&message);
                let lost = done.clone();
                let _ = answer.send(done);
                lost?;
            }
            if let Some(message) = client.receive(Duration::from_millis(100))? {
                dirty |= self.take(&message, &rows);
            }
            if dirty && published.elapsed() >= Duration::from_secs(1) {
                hub.publish(TOPIC, &self.picture("connected", &why));
                dirty = false;
                published = Instant::now();
            }
            if checked.elapsed() > Duration::from_secs(2) {
                if !self.needed(hub) || self.signature() != signature {
                    return client.disconnect();
                }
                checked = Instant::now();
                dirty = true;
            }
        }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        let mut wait = Duration::from_secs(5);
        loop {
            self.config.wait_allowed("mqtt");
            hub.wait_for(TOPIC, IDLE, |watched| {
                watched || !followed().mqtt.is_empty()
            });
            if !self.needed(hub) {
                continue;
            }
            if self.config.account(BROKER.id).is_none() {
                hub.publish(TOPIC, &self.picture("off", SETUP));
                hub.wait_for(TOPIC, IDLE, |_| false);
                continue;
            }
            hub.publish(TOPIC, &self.picture("connecting", ""));
            let (send, inbox) = channel();
            self.seen.lock().unwrap().send = Some(send);
            let began = Instant::now();
            let signature = self.signature();
            let done = self.listen(hub, &inbox);
            self.seen.lock().unwrap().send = None;
            if let Err(why) = done {
                hub.publish(TOPIC, &self.picture("error", &why));
                if began.elapsed() > Duration::from_secs(60) {
                    wait = Duration::from_secs(5);
                }
                let end = Instant::now() + wait;
                while Instant::now() < end && self.signature() == signature {
                    hub.wait_for(TOPIC, Duration::from_secs(3), |_| false);
                }
                wait = (wait * 2).min(Duration::from_secs(60));
            }
        }
    }

    fn state_of(&self, action: &str) -> Option<String> {
        Some(self.seen.lock().unwrap().values.get(action)?.0.clone())
    }

    fn deliver(&self, action: &Account, message: &Value) -> Result<String, String> {
        let name = action.text("name");
        let toggle = action.text("kind") == "toggle";
        let sender = self.seen.lock().unwrap().send.clone();
        let Some(sender) = sender else {
            let account = self.config.account(BROKER.id).ok_or(SETUP)?;
            let mut client = connect(&account, "-send")?;
            let mut state = None;
            if toggle {
                client.subscribe(&[action.text("state").to_owned()])?;
                state = client
                    .receive(Duration::from_secs(2))?
                    .and_then(|found| extract(&found.payload, action.text("field")));
            }
            client.publish(&outgoing(action, state.as_deref(), message)?)?;
            client.disconnect()?;
            return Ok(format!("Sent {name}"));
        };
        let before = self.state_of(&action.id);
        let publication = outgoing(action, before.as_deref(), message)?;
        let (answer, answered) = channel();
        sender
            .send((publication, answer))
            .map_err(|_| "The broker is not connected")?;
        answered
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| "The broker did not take the message")??;
        if !toggle {
            return Ok(format!("Sent {name}"));
        }
        if until(READ_BACK, || self.state_of(&action.id) != before) {
            let on = self
                .state_of(&action.id)
                .is_some_and(|now| lit(action, &now));
            Ok(format!("{name} is {}", if on { "on" } else { "off" }))
        } else {
            Err(format!("Sent, but {name} has not reported a change"))
        }
    }

    pub fn answer(&self, message: &Value) -> Result<Value, String> {
        match message["act"].as_str().unwrap_or_default() {
            "mqtt.actions" => Ok(self
                .config
                .accounts(ACTIONS.id)
                .iter()
                .map(|action| {
                    json!({"id": action.id, "name": action.text("name"), "kind": action.text("kind"), "tap": action.on("tap")})
                })
                .collect()),
            "mqtt.send" | "mqtt.volume" => {
                let id = message["id"].as_str().unwrap_or_default();
                let action = self
                    .config
                    .accounts(ACTIONS.id)
                    .into_iter()
                    .find(|action| action.id == id)
                    .ok_or("That action is no longer set up on the PC")?;
                self.deliver(&action, message).map(Value::from)
            }
            other => Err(format!("unknown action {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Entry;

    fn action(name: &str, values: &[(&str, &str)]) -> Account {
        let config = Config::at(
            std::env::temp_dir().join(format!("slate-mqtt-{}-{name}", std::process::id())),
        )
        .unwrap();
        config
            .update(|settings| {
                settings.services.insert(
                    ACTIONS.id.to_owned(),
                    vec![Entry {
                        id: name.to_owned(),
                        values: values
                            .iter()
                            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                            .collect(),
                    }],
                );
            })
            .unwrap();
        std::fs::remove_dir_all(config.folder()).unwrap();
        config.account(ACTIONS.id).unwrap()
    }

    #[test]
    fn a_message_is_picked_apart_by_its_json_field() {
        let message = br#"{"sensor":{"temp":21.5},"list":["a","b"]}"#;
        assert_eq!(extract(message, "sensor.temp").unwrap(), "21.5");
        assert_eq!(extract(message, "list.1").unwrap(), "b");
        assert_eq!(extract(message, "missing"), None);
        assert_eq!(extract(b" 7 ", "").unwrap(), "7");
        assert_eq!(extract(b"", ""), None);
        assert_eq!(extract(b"text", "field"), None);
    }

    #[test]
    fn a_switch_needs_a_hold_and_a_known_state() {
        let lock = action(
            "lock",
            &[
                ("name", "Lock"),
                ("kind", "toggle"),
                ("topic", "l/set"),
                ("message", "OPEN"),
                ("off", "SHUT"),
            ],
        );
        assert_eq!(
            outgoing(&lock, Some("SHUT"), &json!({})).unwrap_err(),
            "Hold to send Lock"
        );
        let held = json!({"held": true});
        assert_eq!(
            outgoing(&lock, None, &held).unwrap_err(),
            "Slate does not know the state of Lock yet"
        );
        assert_eq!(
            outgoing(&lock, Some("SHUT"), &held).unwrap().payload,
            b"OPEN"
        );
        assert_eq!(
            outgoing(&lock, Some("OPEN"), &held).unwrap().payload,
            b"SHUT"
        );
    }

    #[test]
    fn a_slider_sends_a_number_inside_its_range_and_on_its_step() {
        let dim = action(
            "dim",
            &[
                ("kind", "slider"),
                ("topic", "d/set"),
                ("message", "{\"b\":{value}}"),
                ("min", "0.25"),
                ("max", "10"),
                ("step", "0.5"),
                ("tap", "yes"),
            ],
        );
        let sent = |value: f64| {
            String::from_utf8(
                outgoing(&dim, None, &json!({"value": value}))
                    .unwrap()
                    .payload,
            )
            .unwrap()
        };
        assert_eq!(sent(1.2), "{\"b\":1.25}");
        assert_eq!(sent(99.0), "{\"b\":10}");
        assert_eq!(sent(-4.0), "{\"b\":0.25}");
    }

    #[test]
    fn publishing_never_uses_wildcards() {
        let wild = action("wild", &[("topic", "a/#"), ("tap", "yes")]);
        assert!(outgoing(&wild, None, &json!({})).is_err());
        assert!(filter("a/#").is_ok() && filter("a/#/b").is_err() && filter("a+/b").is_err());
    }

    #[test]
    fn switching_mqtt_off_closes_the_connection_to_the_broker() {
        use crate::collect::house::mqtt::tests::read_packet;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        let folder = std::env::temp_dir().join(format!("slate-mqtt-off-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        config
            .update(|settings| {
                settings.services.insert(
                    BROKER.id.to_owned(),
                    vec![Entry {
                        id: "off-test".to_owned(),
                        values: [("address", "127.0.0.1"), ("port", port.as_str())]
                            .map(|(key, value)| (key.to_owned(), value.to_owned()))
                            .into(),
                    }],
                );
            })
            .unwrap();
        let switched = config.clone();
        let broker = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut buffer = Vec::new();
            read_packet(&mut stream, &mut buffer);
            std::io::Write::write_all(&mut stream, &[0x20, 2, 0, 0]).unwrap();
            switched
                .update(|settings| settings.switch("mqtt", false))
                .unwrap();
            read_packet(&mut stream, &mut buffer).0
        });
        let hub = Hub::default();
        hub.watch(1, &json!({"mqtt": 1000}));
        let (_send, inbox) = channel();
        assert_eq!(Broker::new(config.clone()).listen(&hub, &inbox), Ok(()));
        assert_eq!(broker.join().unwrap(), 0xe0);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
