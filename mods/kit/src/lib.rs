use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

pub const BANNERS: &str = "banners";
const PATIENCE: Duration = Duration::from_secs(20);

type Out = Box<dyn Write + Send>;
type Answer = Result<Value, String>;

pub trait Mod: Send + Sync {
    fn asked(&self, what: &str, message: &Value) -> Answer;

    fn told(&self, _topic: &str, _value: &Value) {}

    fn settings_changed(&self) {}

    fn off(&self) -> Result<(), String> {
        Ok(())
    }
}

pub struct Slate {
    pub folder: PathBuf,
    out: Mutex<Out>,
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, Sender<Answer>>>,
    settings: Mutex<Value>,
    shown: Mutex<BTreeSet<String>>,
    changed: Condvar,
    showing: Mutex<BTreeMap<String, Value>>,
}

fn answer_in(message: &Value) -> Answer {
    match message["error"].as_str() {
        Some(why) => Err(why.to_owned()),
        None => Ok(message["value"].clone()),
    }
}

impl Slate {
    pub fn new(hello: &Value, out: Out) -> Self {
        Self {
            folder: hello["folder"].as_str().unwrap_or(".").into(),
            out: Mutex::new(out),
            next: AtomicU64::new(1),
            waiting: Mutex::default(),
            settings: Mutex::new(hello["settings"].clone()),
            shown: Mutex::default(),
            changed: Condvar::new(),
            showing: Mutex::default(),
        }
    }

    fn say(&self, message: &Value) {
        let mut out = self.out.lock().unwrap();
        if writeln!(out, "{message}")
            .and_then(|()| out.flush())
            .is_err()
        {
            std::process::exit(0);
        }
    }

    fn ask(&self, mut message: Value) -> Answer {
        let (answer, answered) = channel();
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.waiting.lock().unwrap().insert(id, answer);
        message["id"] = id.into();
        self.say(&message);
        let came = answered.recv_timeout(PATIENCE);
        self.waiting.lock().unwrap().remove(&id);
        came.unwrap_or_else(|_| Err("Slate did not answer".to_owned()))
    }

    pub fn read(&self, topics: &[&str], fresh: bool) -> Answer {
        self.ask(json!({"t": "read", "topics": topics, "fresh": fresh}))
    }

    pub fn act(&self, what: &Value) -> Answer {
        self.ask(json!({"t": "do", "do": what}))
    }

    pub fn boards(&self, device: &str) -> Answer {
        self.ask(json!({"t": "boards", "device": device}))
    }

    pub fn change(&self, device: &str, change: &Value) -> Answer {
        self.ask(json!({"t": "change", "device": device, "change": change}))
    }

    pub fn watch(&self, topics: &[(&str, u64)]) {
        let topics = topics.iter().copied().collect::<BTreeMap<_, _>>();
        self.say(&json!({"t": "watch", "topics": topics}));
    }

    pub fn show(&self, widget: &str, view: Value) {
        let mut showing = self.showing.lock().unwrap();
        if showing.get(widget) != Some(&view) {
            self.say(&json!({"t": "show", "widget": widget, "view": view}));
            showing.insert(widget.to_owned(), view);
        }
    }

    pub fn asking(&self, notices: &[Value]) {
        self.say(&json!({"t": "asking", "asking": notices}));
    }

    pub fn state(&self, state: &Value) {
        self.say(&json!({"t": "state", "state": state}));
    }

    pub fn setting(&self, key: &str) -> String {
        self.settings.lock().unwrap()[key]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    pub fn on(&self, key: &str) -> bool {
        self.settings.lock().unwrap()[key] == true
    }

    pub fn lines(&self, key: &str) -> Vec<String> {
        self.setting(key)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    }

    pub fn shows(&self, widget: &str) -> bool {
        self.shown.lock().unwrap().contains(widget)
    }

    pub fn wait_shown(&self, widgets: &[&str]) {
        let shown = self.shown.lock().unwrap();
        drop(
            self.changed
                .wait_while(shown, |shown| {
                    !widgets.iter().any(|widget| shown.contains(*widget))
                })
                .unwrap(),
        );
    }

    pub fn answered(&self, message: &Value) {
        let id = message["id"].as_u64().unwrap_or_default();
        if let Some(waiting) = self.waiting.lock().unwrap().remove(&id) {
            let _ = waiting.send(answer_in(message));
        }
    }

    fn heard(self: &Arc<Self>, one: &Arc<dyn Mod>, message: Value) {
        match message["t"].as_str().unwrap_or_default() {
            "answer" => self.answered(&message),
            "settings" => {
                *self.settings.lock().unwrap() = message["settings"].clone();
                one.settings_changed();
            }
            "shown" => {
                *self.shown.lock().unwrap() = message["widgets"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .chain((message["banners"] == true).then_some(BANNERS))
                    .map(str::to_owned)
                    .collect();
                self.changed.notify_all();
            }
            "topic" => one.told(
                message["topic"].as_str().unwrap_or_default(),
                &message["value"],
            ),
            "ask" => {
                let (slate, one) = (self.clone(), one.clone());
                thread::spawn(move || {
                    let what = message["what"].as_str().unwrap_or_default();
                    let answer = if what == "off" {
                        one.off().map(|()| Value::Null)
                    } else {
                        one.asked(what, &message)
                    };
                    let mut reply = match answer {
                        Ok(value) => json!({"value": value}),
                        Err(why) => json!({"error": why}),
                    };
                    reply["t"] = "answer".into();
                    reply["id"] = message["id"].clone();
                    slate.say(&reply);
                });
            }
            _ => {}
        }
    }
}

pub fn run(start: impl FnOnce(Arc<Slate>) -> Arc<dyn Mod>) {
    let mut lines = std::io::stdin()
        .lock()
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok());
    let Some(hello) = lines.next().filter(|hello| hello["t"] == "hello") else {
        eprintln!("This program is a mod. Slate starts it");
        return;
    };
    let slate = Arc::new(Slate::new(&hello, Box::new(std::io::stdout())));
    let one = start(slate.clone());
    for message in lines {
        slate.heard(&one, message);
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Written(Arc<Mutex<Vec<u8>>>);

    impl Write for Written {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Written {
        fn lines(&self) -> Vec<Value> {
            String::from_utf8(self.0.lock().unwrap().clone())
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect()
        }

        fn wait_for(&self, count: usize) -> Vec<Value> {
            for _ in 0..500 {
                let lines = self.lines();
                if lines.len() >= count {
                    return lines;
                }
                thread::sleep(Duration::from_millis(10));
            }
            panic!("only {:?} was said", self.lines());
        }
    }

    struct Lamp;

    impl Mod for Lamp {
        fn asked(&self, what: &str, message: &Value) -> Answer {
            match what {
                "press" => Ok(json!({"say": message["with"]})),
                _ => Err(format!("The lamp cannot {what}")),
            }
        }
    }

    fn lamp() -> (Arc<Slate>, Arc<dyn Mod>, Written) {
        let written = Written::default();
        let hello = json!({"folder": "C:/lamp", "settings": {"on": true, "rooms": " hall \n\nden", "name": " Desk "}});
        let slate = Arc::new(Slate::new(&hello, Box::new(written.clone())));
        (slate, Arc::new(Lamp), written)
    }

    #[test]
    fn what_slate_asks_is_answered_under_its_number() {
        let (slate, one, written) = lamp();
        slate.heard(
            &one,
            json!({"t": "ask", "id": 7, "what": "press", "with": "hall"}),
        );
        assert_eq!(
            written.wait_for(1)[0],
            json!({"t": "answer", "id": 7, "value": {"say": "hall"}})
        );
        slate.heard(&one, json!({"t": "ask", "id": 8, "what": "sing"}));
        assert_eq!(
            written.wait_for(2)[1],
            json!({"t": "answer", "id": 8, "error": "The lamp cannot sing"})
        );
        slate.heard(&one, json!({"t": "ask", "id": 9, "what": "off"}));
        assert_eq!(
            written.wait_for(3)[2],
            json!({"t": "answer", "id": 9, "value": null})
        );
    }

    #[test]
    fn what_a_mod_asks_waits_for_its_own_answer() {
        let (slate, one, written) = lamp();
        let asking = slate.clone();
        let read = thread::spawn(move || asking.read(&["stats"], true));
        let asked = written.wait_for(1)[0].clone();
        assert_eq!(
            (&asked["t"], &asked["topics"]),
            (&json!("read"), &json!(["stats"]))
        );
        slate.heard(&one, json!({"t": "answer", "id": 99, "value": 1}));
        slate.heard(&one, json!({"t": "answer", "id": asked["id"], "value": 2}));
        assert_eq!(read.join().unwrap(), Ok(json!(2)));
    }

    #[test]
    fn a_widget_is_sent_only_when_it_changed() {
        let (slate, one, written) = lamp();
        slate.show("rooms", json!({"rows": []}));
        slate.show("rooms", json!({"rows": []}));
        slate.show("rooms", json!({"rows": [{"title": "Hall"}]}));
        assert_eq!(written.lines().len(), 2);
        assert!(!slate.shows("rooms"));
        slate.heard(&one, json!({"t": "shown", "widgets": ["rooms"]}));
        assert!(slate.shows("rooms"));
        slate.wait_shown(&["rooms"]);
    }

    #[test]
    fn settings_are_read_as_what_they_are() {
        let (slate, one, _) = lamp();
        assert!(slate.on("on") && !slate.on("off"));
        assert_eq!(slate.setting("name"), "Desk");
        assert_eq!(slate.lines("rooms"), ["hall", "den"]);
        slate.heard(
            &one,
            json!({"t": "settings", "settings": {"name": "Floor"}}),
        );
        assert_eq!(slate.setting("name"), "Floor");
        assert!(!slate.on("on"));
    }
}
