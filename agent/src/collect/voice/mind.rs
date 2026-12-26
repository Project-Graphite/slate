use super::ANSWERABLE;
use crate::collect::program::{Program, that};
use crate::config::Config;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

#[derive(Default)]
struct Foresight {
    busy: bool,
    next: Option<(String, String)>,
    sure: Option<(String, String)>,
}

static WAITS: Mutex<Option<(String, Instant)>> = Mutex::new(None);
static FORESIGHT: Mutex<Foresight> = Mutex::new(Foresight {
    busy: false,
    next: None,
    sure: None,
});

fn mind(config: &Config) -> Option<&'static Program> {
    that(config, |manifest| manifest.voice).filter(|one| one.runs())
}

pub fn wake(config: &Config, device: &str) {
    if let Some(one) = mind(config) {
        let device = json!({"device": device});
        thread::spawn(move || one.ask("wake", &device));
    }
}

pub fn waits(device: Option<&str>) -> bool {
    WAITS
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|(of, at)| Some(of.as_str()) == device && at.elapsed() < ANSWERABLE)
}

pub fn drops(config: &Config, device: Option<&str>) {
    if WAITS.lock().unwrap().take().is_some()
        && let Some(one) = mind(config)
    {
        let asked = json!({"device": device, "do": "drop"});
        thread::spawn(move || one.ask("mind", &asked));
    }
}

pub fn foresee(config: &Config, device: &str, words: &str) {
    let Some(one) = mind(config) else { return };
    let mut foresight = FORESIGHT.lock().unwrap();
    foresight.next = Some((device.to_owned(), words.to_owned()));
    if std::mem::replace(&mut foresight.busy, true) {
        return;
    }
    drop(foresight);
    thread::spawn(move || {
        loop {
            let mut foresight = FORESIGHT.lock().unwrap();
            let Some((device, text)) = foresight.next.take() else {
                foresight.busy = false;
                return;
            };
            drop(foresight);
            let seen = one.ask("foresee", &json!({"device": device, "text": text}));
            if seen.is_ok_and(|seen| seen["sure"] == true) {
                FORESIGHT.lock().unwrap().sure = Some((device, text));
            }
        }
    });
}

pub fn is_sure(device: &str, words: &str) -> bool {
    FORESIGHT
        .lock()
        .unwrap()
        .sure
        .as_ref()
        .is_some_and(|(of, text)| of == device && text == words)
}

pub fn hears(
    config: &Config,
    device: Option<&str>,
    mut said: Value,
) -> Option<Result<Value, String>> {
    let one = mind(config)?;
    said["device"] = device.into();
    WAITS.lock().unwrap().take();
    let answer = one.ask("hear", &said);
    if answer.as_ref().is_ok_and(Value::is_null) {
        return None;
    }
    if let (Ok(reply), Some(device)) = (&answer, device)
        && ["ask", "sure"].iter().any(|key| reply[key].is_string())
    {
        *WAITS.lock().unwrap() = Some((device.to_owned(), Instant::now()));
    }
    Some(answer)
}

pub fn asks(config: &Config, device: Option<String>, message: &Value) -> Result<Value, String> {
    let mut asked = message.clone();
    if device.is_some() {
        asked["device"] = device.into();
    }
    asked["meant"] = message["id"].clone();
    mind(config)
        .ok_or("The assistant is not running on the PC")?
        .ask("mind", &asked)
}
