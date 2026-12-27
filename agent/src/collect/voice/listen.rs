use super::gate::{Gate, RATE};
use super::phrases::{Understood, calls, only_calls};
use super::{ANSWERABLE, Ready, hear, hush, mind, model, ready, reply, tell, words};
use crate::collect::routines;
use crate::config::Config;
use crate::hub::Hub;
use crate::registry::{Apart, Pipe};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

const CHECK: Duration = ms(1_000);
const OPENS: Duration = ms(4_000);
const ECHO: Duration = ms(2_000);
const BEFORE: Duration = ms(300);
const LED: Duration = ms(1_000);
const FIRST: Duration = ms(1_200);
const VOICED: Duration = ms(160);
const ALONE: Duration = ms(1_000);
const UNBROKEN: Duration = ms(6_000);
const WINDOW: Duration = ms(3_600);
const OVERLAP: Duration = ms(1_200);
const PART: Duration = ms(300);
const BREATH: Duration = ms(160);
const PAUSE: Duration = ms(300);
const DOUBT: Duration = ms(600);
const CERTAIN: Duration = ms(450);
const OVER: Duration = ms(900);
const SENTENCE: Duration = ms(700);
const LAST_WORD: Duration = ms(120);
const DEAF: Duration = ms(1_500);
const UNUSED: Duration = ms(6_000);
const RESTING: Duration = ms(30_000);
const SPOKEN: Duration = ms(15_000);
const LONGEST: Duration = ms(30_000);
const LONG: Duration = ms(14_000);
const FULL: Duration = ms(28_000);
const DEAD: f32 = 0.0001;

#[derive(Clone, Copy)]
pub enum Ask {
    Start { dictates: bool },
    Learn,
    Stop { tap: bool },
    Drop,
}

struct Near {
    pages: Value,
    zone: Value,
    guarded: bool,
    hears: bool,
}

struct Open {
    id: Instant,
    asks: Sender<Ask>,
    mic: Apart,
}

struct Opening {
    device: String,
    how: Ask,
    stays: bool,
    at: Instant,
}

static NEAR: Mutex<BTreeMap<String, Near>> = Mutex::new(BTreeMap::new());
static OPEN: Mutex<BTreeMap<String, Open>> = Mutex::new(BTreeMap::new());
static OPENING: Mutex<Option<Opening>> = Mutex::new(None);
static CURRENT: Mutex<Option<String>> = Mutex::new(None);
static CALLED: Mutex<Option<(String, Instant)>> = Mutex::new(None);
static DICTATING: AtomicBool = AtomicBool::new(false);

pub fn dictating() -> bool {
    DICTATING.load(Ordering::Relaxed)
}

pub fn near(device: String, message: &Value) {
    NEAR.lock().unwrap().insert(
        device,
        Near {
            pages: message["pages"].clone(),
            zone: message["zone"].clone(),
            guarded: message["guarded"] == true,
            hears: message["hears"] == true,
        },
    );
}

pub fn zone(device: &str) -> Value {
    NEAR.lock()
        .unwrap()
        .get(device)
        .map_or(Value::Null, |near| near.zone.clone())
}

pub fn guarded(device: &str) -> bool {
    NEAR.lock()
        .unwrap()
        .get(device)
        .is_some_and(|near| near.guarded)
}

fn begun(how: Ask) -> Value {
    json!({
        "t": "voice",
        "hold": true,
        "dictates": matches!(how, Ask::Start { dictates: true }),
        "learns": matches!(how, Ask::Learn),
    })
}

fn nearest(hub: &Hub) -> Option<String> {
    let near = hub.present();
    let last = CURRENT.lock().unwrap().clone();
    let device = near
        .iter()
        .find(|(id, _)| Some(id) == last.as_ref())
        .or(near.first())?;
    Some(device.0.clone())
}

pub fn start(
    hub: &Arc<Hub>,
    config: &Config,
    device: Option<String>,
    how: Ask,
) -> Result<(), String> {
    if !config.allows("voice") {
        return Err("Voice commands are switched off".to_owned());
    }
    let device = device
        .or_else(|| nearest(hub))
        .ok_or("Voice uses the microphone of your phone or tablet. Connect it first")?;
    *CURRENT.lock().unwrap() = Some(device.clone());
    if !model::here(config) {
        tell(hub, Some(&device), &json!({"t": "voice", "missing": true}));
        return Err("Voice needs its speech model first. Download it once, under Voice".to_owned());
    }
    if let Some(near) = NEAR.lock().unwrap().get(&device)
        && !near.hears
    {
        tell(hub, Some(&device), &json!({"t": "voice", "barred": true}));
        return Err(
            "Slate may not use the microphone of the device yet. Allow it there".to_owned(),
        );
    }
    if matches!(how, Ask::Start { dictates: false }) {
        mind::wake(config, &device);
    }
    if let Some(open) = OPEN.lock().unwrap().get_mut(&device)
        && open.asks.send(how).is_ok()
        && (open.mic)(&[1]).is_ok()
    {
        return Ok(());
    }
    if let Some((_, None)) = hub.routes().get(&device) {
        let why = "Slate on the device is older than Slate on the PC. Update it there first";
        tell(hub, Some(&device), &json!({"t": "voice", "failed": why}));
        return Err(why.to_owned());
    }
    let at = Instant::now();
    tell(hub, Some(&device), &begun(how));
    *OPENING.lock().unwrap() = Some(Opening {
        device,
        how,
        stays: false,
        at,
    });
    let hub = hub.clone();
    thread::spawn(move || {
        thread::sleep(OPENS);
        if let Some(late) = OPENING.lock().unwrap().take_if(|one| one.at == at) {
            tell(
                &hub,
                Some(&late.device),
                &json!({"t": "voice", "failed": "The microphone of this device did not open. Bring Slate to the front and try again"}),
            );
        }
    });
    Ok(())
}

pub fn stop(hub: &Hub, device: Option<String>, what: Ask) {
    let Some(device) = device.or_else(|| CURRENT.lock().unwrap().clone()) else {
        return;
    };
    let mut opening = OPENING.lock().unwrap();
    if let Some(one) = opening.as_mut().filter(|one| one.device == device) {
        if matches!(what, Ask::Stop { tap: true }) {
            one.stays = true;
        } else {
            *opening = None;
            tell(hub, Some(&device), &json!({"t": "voice", "hold": false}));
        }
    } else if let Some(open) = OPEN.lock().unwrap().get(&device) {
        let _ = open.asks.send(what);
    }
}

pub fn dictate(
    hub: &Arc<Hub>,
    config: &Config,
    device: Option<String>,
    on: bool,
) -> Result<&'static str, String> {
    if on == dictating() {
        return Ok(if on { "Already typing" } else { "Not typing" });
    }
    if on {
        start(hub, config, device, Ask::Start { dictates: true })?;
        stop(hub, None, Ask::Stop { tap: true });
        Ok("Speak, and it is typed into the window in front")
    } else {
        stop(hub, None, Ask::Stop { tap: false });
        Ok("Dictation stopped")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Judged {
    Whole,
    Close,
    #[default]
    Unknown,
}

struct Turn {
    dictates: bool,
    learns: bool,
    held: bool,
    called: bool,
    alone: Option<usize>,
    let_go: Option<Duration>,
    did: bool,
    asks: bool,
    began: Duration,
    since: Duration,
    ready: Ready,
    words: String,
    judged: Judged,
    upto: usize,
    due: Duration,
    same: u32,
    typed: Vec<String>,
}

impl Turn {
    fn commands(&self) -> bool {
        !self.dictates && !self.learns
    }
}

#[derive(Debug, PartialEq)]
enum Written {
    Text(String),
    Erased(usize),
    Over,
}

fn written(words: &str, typed: &mut Vec<String>) -> Written {
    let plain = words.to_lowercase();
    let text = match plain.trim_end_matches(['.', '!', ',']) {
        "stop dictating" | "stop dictation" | "stop typing" | "end dictation" => {
            return Written::Over;
        }
        "scratch that" | "delete that" | "undo that" => {
            return Written::Erased(typed.pop().map_or(0, |last| last.chars().count()));
        }
        "new line" => "\n".to_owned(),
        "new paragraph" => "\n\n".to_owned(),
        _ if typed.last().is_none_or(|last| last.ends_with('\n')) => words.to_owned(),
        _ => format!(" {words}"),
    };
    typed.push(text.clone());
    Written::Text(text)
}

fn first(device: &str) -> bool {
    let mut called = CALLED.lock().unwrap();
    let echo = called
        .as_ref()
        .is_some_and(|(by, at)| by != device && at.elapsed() < ECHO);
    if !echo {
        *called = Some((device.to_owned(), Instant::now()));
    }
    !echo
}

struct Listener<'a> {
    hub: &'a Hub,
    config: &'a Config,
    device: &'a str,
    keyword: String,
    ear: &'a mut dyn FnMut(&[f32]) -> Result<String, String>,
    gate: Gate,
    clock: Duration,
    looked: usize,
    unbroken: bool,
    broken: Option<String>,
    deaf: Option<Instant>,
    turn: Option<Turn>,
}

impl<'a> Listener<'a> {
    fn new(
        hub: &'a Hub,
        config: &'a Config,
        device: &'a str,
        ear: &'a mut dyn FnMut(&[f32]) -> Result<String, String>,
    ) -> Self {
        Self {
            hub,
            config,
            device,
            keyword: config.read(|settings| settings.voice.keyword.clone()),
            ear,
            gate: Gate::default(),
            clock: Duration::ZERO,
            looked: 0,
            unbroken: false,
            broken: None,
            deaf: None,
            turn: None,
        }
    }

    fn tell(&self, mut message: Value) {
        message["t"] = "voice".into();
        tell(self.hub, Some(self.device), &message);
    }

    fn hear(&mut self, sound: &[f32]) -> String {
        let heard = (self.ear)(sound);
        self.broken = heard.as_ref().err().cloned();
        heard.unwrap_or_else(|why| {
            crate::log::write(&format!("voice: {why}"));
            String::new()
        })
    }

    fn is_called(&self, text: &str) -> bool {
        calls(text, &self.keyword).iter().any(|call| {
            call.first && call.apart && !self.unbroken
                || matches!(
                    self.ready().understand(&[call.rest.to_owned()]),
                    Understood::Sure(heard) if call.apart || !heard.slots.contains_key("text")
                )
        })
    }

    fn ready(&self) -> Ready {
        let pages = NEAR
            .lock()
            .unwrap()
            .get(self.device)
            .map_or(Value::Null, |near| near.pages.clone());
        ready(self.hub, self.config, &pages)
    }

    fn step(&mut self, fresh: &[u8]) {
        if self.deaf.is_some_and(|until| Instant::now() < until) {
            return;
        }
        self.deaf = None;
        self.gate.add(fresh, self.turn.is_some());
        self.clock += super::gate::length(fresh.len() / 2);
        if self.turn.is_some() {
            self.follow();
        } else {
            self.wait();
        }
    }

    fn wait(&mut self) {
        if self.keyword.is_empty() || !self.gate.spoke() {
            self.gate.keep(BEFORE);
            return;
        }
        let quiet = self.gate.quiet();
        self.unbroken |= self.gate.long() >= UNBROKEN;
        let paused = quiet >= PAUSE && self.gate.ended() > self.looked;
        let looks = paused
            || self.unbroken && self.gate.long() >= WINDOW
            || self.looked == 0 && self.gate.speech() >= FIRST;
        if looks && self.gate.voiced() >= VOICED {
            self.look(paused);
        }
        if self.turn.is_none() && quiet >= OVER {
            self.forget();
        }
    }

    fn look(&mut self, paused: bool) {
        self.looked = self.gate.ended();
        let alone = paused && self.gate.speech() <= ALONE;
        if alone {
            let sound = self.gate.alone();
            let text = self.hear(&sound);
            if only_calls(&text, &self.keyword) {
                if first(self.device) {
                    self.begin(Ask::Start { dictates: false }, false, true);
                    if let Some(turn) = self.turn.as_mut() {
                        turn.alone = Some(self.looked);
                    }
                    self.follow();
                }
                return;
            }
        }
        let began = Instant::now();
        let sound = self.gate.sound().to_vec();
        let text = self.hear(&sound);
        if self.is_called(&text) && first(self.device) {
            self.begin(Ask::Start { dictates: false }, false, true);
            if self.read(&text, began.elapsed()) {
                self.decide(self.gate.quiet());
            }
        } else if self.unbroken {
            self.gate.keep(OVERLAP);
            self.looked = self.gate.ended();
        } else if paused && !alone {
            self.forget();
        }
    }

    fn forget(&mut self) {
        self.gate.clear();
        (self.looked, self.unbroken) = (0, false);
    }

    fn begin(&mut self, how: Ask, held: bool, called: bool) {
        let dictates = matches!(how, Ask::Start { dictates: true });
        let learns = matches!(how, Ask::Learn);
        if !called {
            self.gate.keep(BEFORE);
        }
        self.gate.loudest = 0.0;
        self.turn = Some(Turn {
            dictates,
            learns,
            held,
            called,
            alone: None,
            let_go: None,
            did: false,
            asks: false,
            began: self.clock,
            since: self.clock,
            ready: self.ready(),
            words: String::new(),
            judged: Judged::Unknown,
            upto: 0,
            due: PART,
            same: 0,
            typed: Vec::new(),
        });
        *CURRENT.lock().unwrap() = Some(self.device.to_owned());
        DICTATING.store(dictates, Ordering::Relaxed);
        if called {
            mind::wake(self.config, self.device);
        }
        if learns {
            words::learns(self.hub, true);
        }
        self.tell(begun(how));
        hush(self.config, true);
    }

    fn asked(&mut self, ask: Ask) {
        match (ask, self.turn.as_mut()) {
            (Ask::Start { dictates }, Some(turn))
                if !turn.held && !turn.learns && turn.dictates == dictates =>
            {
                turn.let_go = Some(self.clock);
            }
            (how @ (Ask::Start { .. } | Ask::Learn), turn) => {
                if turn.is_some() {
                    self.finish();
                }
                self.begin(how, true, false);
            }
            (Ask::Stop { tap: true }, Some(turn)) => turn.held = false,
            (Ask::Stop { tap: false }, Some(turn)) => turn.let_go = Some(self.clock),
            (Ask::Drop, Some(_)) => self.end(None),
            (_, None) => {}
        }
    }

    fn end(&mut self, saying: Option<Value>) {
        if self.turn.take().is_some_and(|turn| turn.learns) {
            words::learns(self.hub, false);
        }
        self.forget();
        DICTATING.store(false, Ordering::Relaxed);
        hush(self.config, false);
        if let Some(message) = saying {
            self.tell(message);
        }
    }

    fn judge(&self, words: &str) -> Judged {
        let Some(turn) = self.turn.as_ref().filter(|turn| turn.commands()) else {
            return Judged::Unknown;
        };
        if words.is_empty() {
            return Judged::Unknown;
        }
        if reply(Some(self.device), words).is_some() {
            return Judged::Whole;
        }
        match turn
            .ready
            .understand(&turn.ready.readings(words.to_owned()))
        {
            Understood::Sure(heard) if heard.slots.contains_key("text") => Judged::Unknown,
            Understood::Sure(heard) if heard.whole => Judged::Whole,
            Understood::Sure(_) => Judged::Close,
            Understood::Unsure(_) => Judged::Unknown,
        }
    }

    fn catch_up(&mut self) -> bool {
        let began = Instant::now();
        let sound = self.gate.sound().to_vec();
        let text = self.hear(&sound);
        self.read(&text, began.elapsed())
    }

    fn command(&mut self, text: &str) -> Option<String> {
        if !self.turn.as_ref()?.called {
            return Some(text.to_owned());
        }
        if let Some(call) = calls(text, &self.keyword).first() {
            return Some(call.rest.to_owned());
        }
        let Some(alone) = self.turn.as_ref()?.alone else {
            self.end(Some(json!({"hold": false})));
            return None;
        };
        if self.gate.ended() == alone {
            return Some(String::new());
        }
        let after = self.gate.sound()[alone..].to_vec();
        Some(self.hear(&after))
    }

    fn read(&mut self, text: &str, took: Duration) -> bool {
        let Some(words) = self.command(text) else {
            return false;
        };
        let (upto, due) = (self.gate.ended(), self.gate.long() + PART.max(took * 3));
        let fresh = self.turn.as_ref().is_some_and(|turn| turn.words != words);
        let judged = fresh.then(|| self.judge(&words));
        let Some(turn) = self.turn.as_mut() else {
            return false;
        };
        (turn.upto, turn.due) = (upto, due);
        if let Some(judged) = judged {
            (turn.words, turn.same, turn.judged) = (words, 0, judged);
            let words = turn.words.clone();
            if turn.commands() && turn.judged == Judged::Unknown && !words.is_empty() {
                mind::foresee(self.config, self.device, &words);
            }
            let shown = if turn.dictates {
                words::joined(&turn.ready.spelling.spelled(&words))
            } else {
                words
            };
            self.tell(json!({"words": shown}));
        } else {
            turn.same += 1;
        }
        true
    }

    fn follow(&mut self) {
        let Some(turn) = self.turn.as_ref() else {
            return;
        };
        if let Some(at) = turn.let_go {
            if self.clock >= at + LAST_WORD {
                self.finish();
            }
            return;
        }
        let lasts = self.clock - turn.since;
        let patience = if turn.dictates {
            RESTING
        } else if turn.asks || turn.learns {
            ANSWERABLE
        } else {
            UNUSED
        };
        if !turn.held && turn.words.is_empty() && lasts >= patience {
            self.finish();
            return;
        }
        let over = if turn.held {
            lasts >= LONGEST
        } else {
            lasts >= SPOKEN || self.clock - turn.began >= LONGEST
        };
        if !turn.dictates && over {
            self.finish();
            return;
        }
        if !self.gate.spoke() {
            self.gate.keep(LED);
            return;
        }
        let quiet = self.gate.quiet();
        if self.gate.ended() > turn.upto && (quiet >= BREATH || self.gate.long() >= turn.due) {
            if !self.catch_up() {
                return;
            }
        } else if quiet < BREATH {
            return;
        }
        self.decide(quiet);
    }

    fn decide(&mut self, quiet: Duration) {
        let Some(turn) = self.turn.as_ref() else {
            return;
        };
        if turn.words.is_empty() {
            if quiet >= OVER {
                self.next();
            }
            return;
        }
        let long = self.gate.long();
        let done = if !turn.commands() {
            let pause = match (turn.held, long >= LONG) {
                (true, false) => Duration::MAX,
                (false, false) => SENTENCE,
                (_, true) => PAUSE,
            };
            quiet >= pause || long >= FULL
        } else {
            match turn.judged {
                Judged::Whole => quiet >= PAUSE || turn.same >= 3,
                Judged::Close => quiet >= DOUBT || turn.same >= 4,
                Judged::Unknown => {
                    !turn.held
                        && (quiet >= OVER
                            || turn.same >= 6
                            || quiet >= CERTAIN && mind::is_sure(self.device, &turn.words))
                }
            }
        };
        if done {
            let stays = turn.held || !turn.commands();
            if self.carry_out() && !stays && !self.asks() {
                self.end(None);
            }
        }
    }

    fn next(&mut self) {
        self.forget();
        if let Some(turn) = self.turn.as_mut() {
            turn.called = false;
            turn.words.clear();
            turn.judged = Judged::Unknown;
            (turn.upto, turn.due, turn.same) = (0, PART, 0);
        }
    }

    fn asks(&self) -> bool {
        self.turn.as_ref().is_some_and(|turn| turn.asks)
    }

    fn carry_out(&mut self) -> bool {
        let Some(turn) = self.turn.as_mut() else {
            return false;
        };
        let words = std::mem::take(&mut turn.words);
        (turn.did, turn.since) = (true, self.clock);
        if turn.learns {
            if words::sample(self.hub, &words) >= words::SAMPLES {
                self.end(Some(json!({"hold": false})));
                return false;
            }
            self.tell(json!({"words": ""}));
        } else if turn.dictates {
            let said = turn.ready.spelling.spelled(&words);
            let mut told = json!({"words": ""});
            let done = match written(&words::joined(&said), &mut turn.typed) {
                Written::Text(text) => {
                    if !text.trim().is_empty() {
                        told["typed"] = json!(said);
                    }
                    routines::ask(&json!({"act": "input.text", "text": text})).map(drop)
                }
                Written::Erased(count) => {
                    routines::ask(&json!({"act": "input.erase", "count": count})).map(drop)
                }
                Written::Over => {
                    self.end(Some(json!({"hold": false})));
                    return false;
                }
            };
            if let Err(why) = done {
                self.end(Some(json!({"failed": why})));
                return false;
            }
            if told["typed"].is_array() {
                words::typed(self.hub, said);
            }
            self.tell(told);
        } else {
            let texts = turn.ready.readings(words);
            let done = hear(
                self.hub,
                self.config,
                &turn.ready,
                Some(self.device),
                &texts,
                false,
            );
            turn.asks = done
                .as_ref()
                .is_ok_and(|done| done["ask"].is_string() || done["sure"].is_string());
            self.deaf = done
                .as_ref()
                .ok()
                .and_then(|done| done["speaks"].as_u64())
                .map(|speaks| Instant::now() + ms(speaks) + LAST_WORD);
            self.tell(match done {
                Ok(answer) => json!({"answer": answer}),
                Err(why) => json!({"failed": why}),
            });
        }
        self.next();
        true
    }

    fn finish(&mut self) {
        let loudest = self.gate.loudest;
        let unread = self.turn.as_ref().is_some_and(|turn| {
            self.gate.ended() > turn.upto || turn.let_go.is_some() && !self.gate.spoke()
        });
        if unread && loudest >= DEAD && self.gate.long() >= PART && !self.catch_up() {
            return;
        }
        let Some(turn) = self.turn.as_ref() else {
            return;
        };
        let (did, commands) = (turn.did, turn.commands());
        if !turn.words.is_empty() {
            if !self.carry_out() {
                return;
            }
            match self.turn.as_mut().filter(|turn| turn.asks) {
                Some(turn) => {
                    if turn.held || turn.let_go.is_some() {
                        turn.began = self.clock;
                    }
                    (turn.held, turn.let_go) = (false, None);
                }
                None => self.end((!commands).then(|| json!({"hold": false}))),
            }
        } else if let Some(why) = self.broken.take() {
            self.end(Some(json!({"failed": why})));
        } else if did || !commands {
            self.end(Some(json!({"hold": false})));
        } else if loudest < DEAD {
            self.end(Some(json!({"failed": "The microphone of this device gives no sound. Another app may be using it"})));
        } else {
            self.end(Some(json!({"failed": "Nothing was heard"})));
        }
    }
}

fn warm(config: &Arc<Config>) {
    let config = config.clone();
    thread::spawn(move || {
        if let Err(why) = model::hear(&config, &[0.0; RATE]) {
            crate::log::write(&format!("voice: {why}"));
        }
    });
}

pub fn listen(hub: &Hub, config: &Arc<Config>, hello: &Value, pipe: &mut dyn Pipe) {
    let device = hello["device"].as_str().unwrap_or_default();
    let ready = json!({"ok": true, "say": "This device is the microphone for voice"});
    if pipe.send(format!("{ready}\n").as_bytes()).is_err() {
        return;
    }
    let (send, asks) = channel();
    let id = Instant::now();
    if let Some(one) = OPENING.lock().unwrap().take_if(|one| one.device == device) {
        let _ = send.send(one.how);
        if one.stays {
            let _ = send.send(Ask::Stop { tap: true });
        }
    }
    OPEN.lock().unwrap().insert(
        device.to_owned(),
        Open {
            id,
            asks: send,
            mic: pipe.apart(),
        },
    );
    let mut mic = pipe.apart();
    let mut ear = |sound: &[f32]| model::hear(config, sound);
    let mut listener = Listener::new(hub, config, device, &mut ear);
    let (mut on, mut here, mut checked) = (false, false, None::<Instant>);
    let mut heard = Instant::now();
    loop {
        for ask in asks.try_iter() {
            heard = Instant::now();
            listener.asked(ask);
        }
        if checked.is_none_or(|at| at.elapsed() >= CHECK) {
            checked = Some(Instant::now());
            if !pipe.alive() || !config.allows("voice") {
                break;
            }
            listener.keyword = config.read(|settings| settings.voice.keyword.clone());
            if !here && model::here(config) {
                here = true;
                warm(config);
            }
        }
        let wanted = listener.turn.is_some() || here && !listener.keyword.is_empty();
        if wanted != on {
            on = wanted;
            heard = Instant::now();
            if on {
                listener.gate = Gate::default();
            }
            if mic(&[on.into()]).is_err() {
                break;
            }
        }
        let Ok(fresh) = pipe.take(if on { PART } else { CHECK }) else {
            break;
        };
        if !fresh.is_empty() {
            heard = Instant::now();
            for ask in asks.try_iter() {
                listener.asked(ask);
            }
            listener.step(&fresh);
        } else if listener.turn.is_some() && heard.elapsed() >= DEAF {
            listener.finish();
        }
    }
    if listener.turn.is_some() {
        listener.end(Some(json!({"hold": false})));
    }
    let mut open = OPEN.lock().unwrap();
    if open.get(device).is_some_and(|one| one.id == id) {
        open.remove(device);
    }
    if open.is_empty() {
        model::rest();
    }
}
#[cfg(test)]
pub mod tests {
    use super::super::ready::READY;
    use super::*;
    use std::cell::RefCell;
    use std::sync::mpsc::Receiver;
    use std::sync::{MutexGuard, PoisonError};

    fn tone(milliseconds: usize, loud: f32) -> Vec<u8> {
        (0..RATE / 1_000 * milliseconds)
            .map(|at| ((at as f32 * 0.2).sin() * loud * 32_768.0) as i16)
            .flat_map(i16::to_le_bytes)
            .collect()
    }

    static ROOMS: Mutex<()> = Mutex::new(());

    pub fn speak(
        server: (&Hub, &Config, &str),
        told: &Receiver<Arc<str>>,
        real: &Config,
        sound: &[u8],
    ) -> (Duration, String) {
        *CALLED.lock().unwrap() = None;
        let last = sound
            .as_chunks::<2>()
            .0
            .iter()
            .rposition(|one| i16::from_le_bytes(*one).unsigned_abs() > 600)
            .unwrap();
        let mut ear = |sound: &[f32]| model::hear(real, sound);
        let mut listener = Listener::new(server.0, server.1, server.2, &mut ear);
        let silence = vec![0; RATE * 2 * 6];
        let start = Instant::now();
        for (at, part) in sound.chunks(640).chain(silence.chunks(640)).enumerate() {
            thread::sleep((ms(20) * at as u32).saturating_sub(start.elapsed()));
            listener.step(part);
            let ends = |line: &Arc<str>| line.contains("\"answer\"") || line.contains("\"failed\"");
            if let Some(line) = told.try_iter().find(ends) {
                let since = start
                    .elapsed()
                    .saturating_sub(super::super::gate::length(last));
                return (since, line.to_string());
            }
        }
        panic!("nothing was answered")
    }

    struct Room {
        _only: MutexGuard<'static, ()>,
        hub: Hub,
        config: Config,
        told: Receiver<Arc<str>>,
        device: String,
    }

    impl Room {
        fn new(device: &str, keyword: &str) -> Self {
            let only = ROOMS.lock().unwrap_or_else(PoisonError::into_inner);
            *CALLED.lock().unwrap() = None;
            let folder =
                std::env::temp_dir().join(format!("slate-listen-{device}-{}", std::process::id()));
            let config = Config::at(folder).unwrap();
            config
                .update(|settings| {
                    settings.voice.keyword = keyword.to_owned();
                    settings.voice.loud = true;
                    settings.voice.off = READY
                        .iter()
                        .map(|one| one.id.to_owned())
                        .filter(|id| id != "page" && id != "timers")
                        .collect();
                })
                .unwrap();
            let hub = Hub::default();
            let (out, told) = channel();
            hub.join(device.to_owned(), device.to_owned(), out);
            near(
                device.to_owned(),
                &json!({"hears": true, "pages": [{"id": "p1", "name": "Agents"}, {"id": "p2", "name": "Deck"}]}),
            );
            Self {
                _only: only,
                hub,
                config,
                told,
                device: device.to_owned(),
            }
        }

        fn told(&self) -> Vec<String> {
            self.told
                .try_iter()
                .map(|line| {
                    let line = serde_json::from_str::<Value>(&line).unwrap();
                    ["answer", "failed", "hold", "words"]
                        .iter()
                        .find(|key| !line[**key].is_null())
                        .map(|key| match line[*key]["did"].as_str() {
                            Some(did) => format!("did {did}"),
                            None if line[*key]["maybe"].is_array() => "unsure".to_owned(),
                            None if line[*key]["sure"].is_string() => "answer sure".to_owned(),
                            None => format!("{key} {}", line[*key]),
                        })
                        .unwrap()
                })
                .collect()
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.config.folder());
        }
    }

    fn play(listener: &mut Listener, sound: &[u8]) {
        for part in sound.chunks(640) {
            listener.step(part);
        }
    }

    #[test]
    fn a_keyword_and_its_command_run_in_one_go_and_other_talk_is_left_alone() {
        let room = Room::new("one-go", "slate");
        let heard = RefCell::new(0);
        let mut ear = |sound: &[f32]| {
            *heard.borrow_mut() += 1;
            Ok(match super::super::gate::length(sound.len()).as_millis() {
                0..1_300 => "Slate, show",
                _ => "Slate, show agents.",
            }
            .to_owned())
        };
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        play(&mut listener, &tone(1_000, 0.002));
        play(&mut listener, &tone(1_500, 0.05));
        play(&mut listener, &tone(280, 0.002));
        assert!(!room.told().iter().any(|line| line.starts_with("did")));
        play(&mut listener, &tone(40, 0.002));
        assert_eq!(room.told(), ["did Agents"]);
        assert!(listener.turn.is_none());

        let mut ear = |_: &[f32]| {
            *heard.borrow_mut() += 1;
            Ok("She closed the door and left".to_owned())
        };
        *heard.borrow_mut() = 0;
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        play(&mut listener, &tone(1_000, 0.002));
        play(&mut listener, &tone(5_000, 0.05));
        play(&mut listener, &tone(500, 0.002));
        assert_eq!((room.told().len(), *heard.borrow()), (0, 2));
    }

    #[test]
    fn a_held_key_takes_one_command_after_another_until_it_is_let_go() {
        let room = Room::new("held", "");
        let said = RefCell::new("Show agents.");
        let mut ear = |_: &[f32]| Ok((*said.borrow()).to_owned());
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        listener.asked(Ask::Start { dictates: false });
        play(&mut listener, &tone(200, 0.002));
        play(&mut listener, &tone(700, 0.05));
        play(&mut listener, &tone(400, 0.002));
        assert_eq!(room.told().last().unwrap(), "did Agents");
        *said.borrow_mut() = "Go to deck";
        play(&mut listener, &tone(700, 0.05));
        listener.asked(Ask::Stop { tap: false });
        play(&mut listener, &tone(200, 0.002));
        assert_eq!(room.told().last().unwrap(), "did Deck");
        assert!(listener.turn.is_none());
    }

    #[test]
    fn a_held_key_waits_with_words_that_are_not_a_command_yet() {
        let room = Room::new("waits", "");
        let said = RefCell::new("Show the");
        let mut ear = |_: &[f32]| Ok((*said.borrow()).to_owned());
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        listener.asked(Ask::Start { dictates: false });
        play(&mut listener, &tone(200, 0.002));
        play(&mut listener, &tone(500, 0.05));
        play(&mut listener, &tone(2_000, 0.002));
        assert_eq!(room.told().last().unwrap(), "words \"Show the\"");
        *said.borrow_mut() = "Show the, uh, purple one";
        play(&mut listener, &tone(500, 0.05));
        listener.asked(Ask::Stop { tap: false });
        play(&mut listener, &tone(200, 0.002));
        assert_eq!(room.told().last().unwrap(), "unsure");
    }

    #[test]
    fn what_ends_the_session_waits_for_a_yes_without_the_keyword() {
        let room = Room::new("sure", "slate");
        room.config
            .update(|settings| {
                settings.voice.off.remove("shutdown");
            })
            .unwrap();
        let said = RefCell::new("Slate, shut down the PC.");
        let mut ear = |_: &[f32]| Ok((*said.borrow()).to_owned());
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        play(&mut listener, &tone(1_000, 0.002));
        play(&mut listener, &tone(1_500, 0.05));
        play(&mut listener, &tone(700, 0.002));
        assert!(listener.asks());
        assert_eq!(room.told().last().unwrap(), "answer sure");
        *said.borrow_mut() = "No.";
        play(&mut listener, &tone(300, 0.05));
        play(&mut listener, &tone(400, 0.002));
        assert_eq!(room.told().last().unwrap(), "did Cancelled");
        assert!(listener.turn.is_none());
    }

    #[test]
    fn a_word_that_only_sounds_like_the_keyword_starts_nothing() {
        let room = Room::new("alike", "slate");
        for said in [
            "Slide.",
            "Slayed him, nice.",
            "Slate him, slate him, slate him.",
            "Late, show agents.",
            "Clean slate, show agents.",
            "Slate roof tiles are expensive.",
        ] {
            let mut ear = |_: &[f32]| Ok(said.to_owned());
            let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
            play(&mut listener, &tone(1_000, 0.002));
            play(&mut listener, &tone(500, 0.05));
            play(&mut listener, &tone(500, 0.002));
            play(&mut listener, &tone(2_000, 0.05));
            play(&mut listener, &tone(1_000, 0.002));
            assert!(listener.turn.is_none(), "{said}");
        }
        assert!(room.told().is_empty());
    }

    #[test]
    fn noise_and_talk_in_the_room_never_keep_it_listening() {
        let room = Room::new("noise", "slate");
        room.config
            .update(|settings| {
                settings.voice.off.remove("shutdown");
            })
            .unwrap();
        let lasted = |listener: &mut Listener, sound: &[u8]| {
            let from = listener.clock;
            while listener.turn.is_some() {
                assert!(listener.clock - from < ms(40_000));
                play(listener, sound);
            }
            listener.clock - from
        };

        let at = RefCell::new(0);
        let mut ear = |_: &[f32]| {
            *at.borrow_mut() += 1;
            Ok(format!("talk {}", at.borrow()))
        };
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        listener.asked(Ask::Start { dictates: false });
        listener.asked(Ask::Stop { tap: true });
        assert!(lasted(&mut listener, &tone(200, 0.05)) <= ms(15_200));

        let mut ear = |_: &[f32]| Ok(String::new());
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        listener.asked(Ask::Start { dictates: false });
        listener.asked(Ask::Stop { tap: true });
        let bursts = [tone(400, 0.05), tone(1_000, 0.002)].concat();
        assert!(lasted(&mut listener, &bursts) <= ms(7_400));

        let mut ear = |_: &[f32]| Ok("Shut down the PC.".to_owned());
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        listener.asked(Ask::Start { dictates: false });
        listener.asked(Ask::Stop { tap: true });
        assert!(lasted(&mut listener, &bursts) <= ms(31_400));
    }

    #[test]
    fn a_tap_without_a_word_ends_by_itself_and_says_so() {
        let room = Room::new("tap", "");
        let mut ear = |_: &[f32]| panic!("nothing was said");
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        listener.asked(Ask::Start { dictates: false });
        listener.asked(Ask::Stop { tap: true });
        play(&mut listener, &tone(6_100, 0.002));
        assert_eq!(room.told(), ["hold true", "failed \"Nothing was heard\""]);
    }

    #[test]
    fn a_speech_engine_that_fails_says_why() {
        let room = Room::new("broken", "");
        let mut ear = |_: &[f32]| Err("The speech engine did not start".to_owned());
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        listener.asked(Ask::Start { dictates: false });
        play(&mut listener, &tone(200, 0.002));
        play(&mut listener, &tone(700, 0.05));
        listener.asked(Ask::Stop { tap: false });
        play(&mut listener, &tone(400, 0.002));
        assert_eq!(
            room.told().last().unwrap(),
            "failed \"The speech engine did not start\""
        );
    }

    #[test]
    fn a_word_is_learnt_by_saying_it_three_times() {
        let room = Room::new("learns", "");
        let said = RefCell::new("");
        let mut ear = |_: &[f32]| Ok((*said.borrow()).to_owned());
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        listener.asked(Ask::Learn);
        listener.asked(Ask::Stop { tap: true });
        play(&mut listener, &tone(200, 0.002));
        for word in ["Sayaban.", "Show agents.", "When?"] {
            assert_eq!(words::state(&room.config)["learns"], true);
            *said.borrow_mut() = word;
            play(&mut listener, &tone(700, 0.05));
            play(&mut listener, &tone(900, 0.002));
        }
        assert!(listener.turn.is_none());
        let told = room.told();
        assert_eq!(told.last().unwrap(), "hold false");
        assert!(!told.iter().any(|line| line.starts_with("did")));
        let state = words::state(&room.config);
        assert_eq!(state["learns"], false);
        assert_eq!(
            state["samples"],
            json!([
                {"text": "Sayaban", "everyday": false},
                {"text": "Show agents", "everyday": false},
                {"text": "When", "everyday": true},
            ])
        );
    }

    #[test]
    fn dictation_shows_names_the_way_they_are_spelled() {
        let room = Room::new("spelled", "");
        room.config
            .update(|settings| {
                settings.voice.words = words::tests::entries(&[("Siobhan", &[])]);
            })
            .unwrap();
        let mut ear = |_: &[f32]| Ok("Tell Sayaban I am late.".to_owned());
        let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
        listener.asked(Ask::Start { dictates: true });
        play(&mut listener, &tone(200, 0.002));
        play(&mut listener, &tone(1_500, 0.05));
        assert_eq!(
            room.told().last().unwrap(),
            "words \"Tell Siobhan I am late.\""
        );
        listener.asked(Ask::Drop);
        assert!(listener.turn.is_none());
    }

    #[test]
    #[ignore = "plays the recordings in SLATE_RECORDINGS to the real speech model, without carrying anything out"]
    fn show_what_is_heard() {
        let from = std::path::PathBuf::from(std::env::var("SLATE_RECORDINGS").unwrap());
        let room = Room::new("heard", "slate");
        room.config
            .update(|settings| settings.voice.off.clear())
            .unwrap();
        let real = Config::at(from.join("slate")).unwrap();
        model::hear(&real, &[0.0; RATE]).unwrap();
        let (mut right, mut woken, mut all) = (0, 0, 0);
        for line in std::fs::read_to_string(from.join("list.txt"))
            .unwrap()
            .lines()
        {
            let [file, wanted, said] = line.split('|').collect::<Vec<_>>()[..] else {
                panic!("{line}");
            };
            *CALLED.lock().unwrap() = None;
            super::super::HEARD.lock().unwrap().clear();
            let sound = std::fs::read(from.join(file)).unwrap();
            let (runs, last) = (RefCell::new(0), RefCell::new(Duration::ZERO));
            let texts = RefCell::new(Vec::new());
            let mut ear = |sound: &[f32]| {
                let began = Instant::now();
                let text = model::hear(&real, sound);
                *runs.borrow_mut() += 1;
                *last.borrow_mut() = began.elapsed();
                texts.borrow_mut().extend(text.clone());
                text
            };
            let mut listener = Listener::new(&room.hub, &room.config, &room.device, &mut ear);
            let mut waited = None;
            for part in sound[44..].chunks(640) {
                listener.step(part);
                if waited.is_none() && !super::super::HEARD.lock().unwrap().is_empty() {
                    waited = Some(listener.clock);
                }
            }
            let done = super::super::HEARD
                .lock()
                .unwrap()
                .iter()
                .next()
                .map(|one| (one.text.clone(), one.did.clone()));
            let did = done.as_ref().map_or("-".to_owned(), |(_, did)| {
                did.as_ref().map_or("?".to_owned(), |did| {
                    READY
                        .iter()
                        .find(|one| one.name == did)
                        .map_or("own", |one| one.id)
                        .to_owned()
                })
            });
            let woke = room.told().iter().any(|line| line == "hold true");
            woken += usize::from(woke);
            all += 1;
            right += usize::from(did == wanted);
            println!(
                "{} {file} {wanted} -> {did} | {said} | {:?} | runs {} last {} ms, at {:?} of {:?}, woke {woke}",
                if did == wanted { "ok " } else { "BAD" },
                texts.borrow(),
                runs.borrow(),
                last.borrow().as_millis(),
                waited,
                super::super::gate::length(sound.len() / 2)
            );
        }
        println!("{right} of {all} right, the keyword was heard in {woken}");
    }

    #[test]
    fn dictation_writes_sentences_and_understands_a_few_orders() {
        let mut typed = Vec::new();
        let mut text = |words: &str| written(words, &mut typed);
        assert_eq!(text("Hello Sam."), Written::Text("Hello Sam.".to_owned()));
        assert_eq!(text("See you."), Written::Text(" See you.".to_owned()));
        assert_eq!(text("Scratch that."), Written::Erased(9));
        assert_eq!(text("New line."), Written::Text("\n".to_owned()));
        assert_eq!(text("Bye."), Written::Text("Bye.".to_owned()));
        assert_eq!(text("Stop dictating."), Written::Over);
    }
}
