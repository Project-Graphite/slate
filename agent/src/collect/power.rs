use crate::actions::{hibernate, shutdown, sleep};
use crate::collect::sensors::abilities;
use crate::hub::Hub;
use crate::overlay::{self, Tone};
use crate::server::now_ms;
use serde_json::{Value, json};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

const LONGEST: u64 = 86_400;
const STEP: Duration = Duration::from_secs(1);
const LATE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Doing {
    Sleep,
    Hibernate,
    Restart,
    ShutDown,
    SignOut,
}

impl Doing {
    fn parse(what: &str) -> Option<Self> {
        match what {
            "sleep" => Some(Self::Sleep),
            "hibernate" => Some(Self::Hibernate),
            "restart" => Some(Self::Restart),
            "shutdown" => Some(Self::ShutDown),
            "signout" => Some(Self::SignOut),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Sleep => "sleep",
            Self::Hibernate => "hibernate",
            Self::Restart => "restart",
            Self::ShutDown => "shutdown",
            Self::SignOut => "signout",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Sleep => "The PC sleeps",
            Self::Hibernate => "The PC hibernates",
            Self::Restart => "The PC restarts",
            Self::ShutDown => "The PC shuts down",
            Self::SignOut => "The PC signs out",
        }
    }

    fn perform(self) -> Result<(), String> {
        match self {
            Self::Sleep => sleep(),
            Self::Hibernate => hibernate(),
            Self::Restart => shutdown(&["/r", "/t", "0"]),
            Self::ShutDown => shutdown(&["/s", "/t", "0"]),
            Self::SignOut => shutdown(&["/l"]),
        }
    }
}

pub struct Power {
    hub: Arc<Hub>,
    planned: Mutex<Option<Sender<()>>>,
}

impl Power {
    pub fn new(hub: Arc<Hub>) -> Self {
        hub.publish("power", &json!({"what": null}));
        Self {
            hub,
            planned: Mutex::new(None),
        }
    }

    pub fn drop_plan(&self) {
        if self.planned.lock().unwrap().take().is_some() {
            self.hub.publish("power", &json!({"what": null}));
        }
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let mut planned = self.planned.lock().unwrap();
        match message["act"].as_str().unwrap_or_default() {
            "power.plan" => {
                let (doing, after) = wanted(message)?;
                if doing == Doing::Hibernate && !abilities::hibernates() {
                    return Err("Hibernation is off in Windows on this PC".to_owned());
                }
                let (keep, cancelled) = channel();
                *planned = Some(keep);
                self.hub.publish(
                    "power",
                    &json!({"what": doing.key(), "at": now_ms() + after * 1_000}),
                );
                let hub = self.hub.clone();
                let due = SystemTime::now() + Duration::from_secs(after);
                thread::spawn(move || {
                    while let Ok(left) = due.duration_since(SystemTime::now())
                        && !left.is_zero()
                    {
                        if cancelled.recv_timeout(left.min(STEP)) != Err(RecvTimeoutError::Timeout)
                        {
                            return;
                        }
                    }
                    hub.publish("power", &json!({"what": null}));
                    if slept_through(due, SystemTime::now()) {
                        return;
                    }
                    if let Err(error) = doing.perform() {
                        crate::log::write(&format!("power: {error}"));
                        overlay::tell(Tone::Problem, &error);
                    }
                });
                Ok(format!("{} {}", doing.says(), when(after)).into())
            }
            "power.cancel" => {
                if planned.take().is_some_and(|plan| plan.send(()).is_ok()) {
                    self.hub.publish("power", &json!({"what": null}));
                } else {
                    shutdown(&["/a"])?;
                }
                Ok("Cancelled. The PC stays on".into())
            }
            other => Err(format!("unknown power action {other}")),
        }
    }
}

fn slept_through(due: SystemTime, now: SystemTime) -> bool {
    now.duration_since(due).is_ok_and(|late| late > LATE)
}

fn wanted(message: &Value) -> Result<(Doing, u64), String> {
    let doing = message["what"]
        .as_str()
        .and_then(Doing::parse)
        .ok_or("choose sleep, hibernate, restart, shut down or sign out")?;
    let after = message["after"].as_u64().ok_or("a delay is needed")?;
    (after <= LONGEST)
        .then_some((doing, after))
        .ok_or_else(|| "the delay is longer than a day".to_owned())
}

fn when(seconds: u64) -> String {
    match seconds {
        0 => "now".to_owned(),
        1..120 => format!("in {seconds} seconds"),
        _ => format!("in {} minutes", seconds / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_the_pc_slept_past_is_dropped() {
        let due = SystemTime::now();
        assert!(!slept_through(due, due + STEP));
        assert!(slept_through(due, due + Duration::from_secs(3_600)));
    }

    #[test]
    fn only_a_known_plan_within_a_day_is_taken() {
        assert_eq!(
            wanted(&json!({"what": "sleep", "after": 900})),
            Ok((Doing::Sleep, 900))
        );
        assert_eq!(
            wanted(&json!({"what": "hibernate", "after": 10})),
            Ok((Doing::Hibernate, 10))
        );
        assert!(wanted(&json!({"what": "format", "after": 1})).is_err());
        assert!(wanted(&json!({"what": "restart"})).is_err());
        assert!(wanted(&json!({"what": "restart", "after": LONGEST + 1})).is_err());
        assert_eq!(when(10), "in 10 seconds");
        assert_eq!(when(1_800), "in 30 minutes");
    }
}
