use serde_json::{Value, json};
use slate_mod::Slate;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, OnceLock, Weak};

pub type Heard = Arc<Mutex<Vec<String>>>;

pub fn ok(body: &str) -> (u16, &'static str, String) {
    (200, "", body.to_owned())
}

pub fn server(replies: Vec<(u16, &str, String)>) -> (String, Heard) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = Heard::default();
    let seen = asked.clone();
    let replies = replies
        .into_iter()
        .map(|(status, headers, body)| {
            format!(
                "HTTP/1.1 {status} X\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        })
        .collect::<Vec<_>>();
    std::thread::spawn(move || {
        for reply in replies {
            let (mut socket, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut piece = [0; 4096];
            loop {
                let read = socket.read(&mut piece).unwrap();
                got.extend_from_slice(&piece[..read]);
                let text = String::from_utf8_lossy(&got);
                let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                    let length = head
                        .lines()
                        .filter_map(|line| line.split_once(':'))
                        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, value)| value.trim().parse().ok())
                        .unwrap_or(0);
                    body.len() >= length
                });
                if read == 0 || whole {
                    break;
                }
            }
            seen.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&got).into_owned());
            socket.write_all(reply.as_bytes()).unwrap();
        }
    });
    (address, asked)
}

#[derive(Default)]
pub struct Held {
    pub book: Option<&'static str>,
    pub notes: Vec<Value>,
    pub habits: Vec<Value>,
    pub today: i64,
    pub off: bool,
    pub done: Vec<Value>,
    watched: Vec<Value>,
}

impl Held {
    fn read(&self, topic: &str) -> Value {
        match topic {
            "notes" => json!({"book": self.book, "notes": self.notes}),
            _ => json!({"book": self.book, "day": self.today, "habits": self.habits}),
        }
    }

    fn act(&mut self, message: &Value) -> Result<(), String> {
        self.done.push(message.clone());
        let act = message["act"].as_str().unwrap().to_owned();
        let id = message["id"].clone();
        let today = self.today;
        let list = if act.starts_with("pad.note") {
            &mut self.notes
        } else {
            &mut self.habits
        };
        let at = list.iter().position(|one| one["id"] == id);
        let long = |key: &str, most: usize| {
            message[key]
                .as_str()
                .is_some_and(|text| text.chars().count() > most)
        };
        match act.as_str() {
            "pad.note.save" => {
                if long("name", 80) || long("text", 10_000) {
                    return Err("too long".to_owned());
                }
                let at = at.unwrap_or_else(|| {
                    list.push(json!({"id": id, "name": "", "text": "", "daily": false,
                        "checklist": message["checklist"] == true, "items": []}));
                    list.len() - 1
                });
                for key in ["name", "text", "daily"] {
                    if !message[key].is_null() {
                        list[at][key] = message[key].clone();
                    }
                }
            }
            "pad.note.remove" | "pad.habit.remove" => {
                list.remove(at.ok_or("gone")?);
            }
            "pad.habit.save" => {
                let at = at.unwrap_or_else(|| {
                    list.push(json!({"id": id, "name": "", "perWeek": 7,
                        "recent": [false, false, false, false, false, false, false]}));
                    list.len() - 1
                });
                for key in ["name", "perWeek"] {
                    if !message[key].is_null() {
                        list[at][key] = message[key].clone();
                    }
                }
            }
            "pad.habit.check" => {
                let back = today - message["day"].as_i64().unwrap();
                if !(0..=1).contains(&back) {
                    return Err("only today and yesterday".to_owned());
                }
                list[at.ok_or("gone")?]["recent"][6 - back as usize] = message["done"].clone();
            }
            _ => {
                let items = list[at.ok_or("gone")?]["items"].as_array_mut().unwrap();
                let item = items.iter().position(|item| item["id"] == message["item"]);
                match act.as_str() {
                    "pad.note.item.add" => {
                        let text = message["text"].as_str().unwrap().trim();
                        if text.is_empty() {
                            return Err("Write the item first".to_owned());
                        }
                        items.push(json!({"id": message["item"], "text": text, "done": false}));
                    }
                    "pad.note.item.set" => {
                        items[item.ok_or("gone")?]["done"] = message["done"].clone();
                    }
                    "pad.note.item.remove" => {
                        items.remove(item.ok_or("gone")?);
                    }
                    _ => return Err("unknown".to_owned()),
                }
            }
        }
        Ok(())
    }
}

struct Wire {
    held: Arc<Mutex<Held>>,
    slate: Arc<OnceLock<Weak<Slate>>>,
    said: Vec<u8>,
}

impl Write for Wire {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.said.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let message: Value = serde_json::from_slice(&std::mem::take(&mut self.said))?;
        let mut held = self.held.lock().unwrap();
        let answer = match message["t"].as_str().unwrap() {
            "read" => {
                let topic = message["topics"][0].as_str().unwrap();
                json!({"value": if held.off {
                    json!({"values": {}, "off": {topic: "off"}})
                } else {
                    json!({"values": {topic: held.read(topic)}, "off": {}})
                }})
            }
            "do" => match held.act(&message["do"]) {
                Ok(()) => json!({"value": "Saved on the PC"}),
                Err(why) => json!({"error": why}),
            },
            _ => {
                held.watched.push(message["topics"].clone());
                return Ok(());
            }
        };
        drop(held);
        let mut answer = answer;
        answer["id"] = message["id"].clone();
        if let Some(slate) = self.slate.get().and_then(Weak::upgrade) {
            slate.answered(&answer);
        }
        Ok(())
    }
}

pub struct Pad {
    pub slate: Arc<Slate>,
    pub held: Arc<Mutex<Held>>,
}

impl Pad {
    pub fn new(hello: Value) -> Self {
        let held = Arc::new(Mutex::new(Held::default()));
        let back = Arc::new(OnceLock::new());
        let wire = Wire {
            held: held.clone(),
            slate: back.clone(),
            said: Vec::new(),
        };
        let slate = Arc::new(Slate::new(&hello, Box::new(wire)));
        back.set(Arc::downgrade(&slate)).unwrap();
        Self { slate, held }
    }

    pub fn watched(&self) -> Vec<Value> {
        self.held.lock().unwrap().watched.clone()
    }
}
