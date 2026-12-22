use ring::digest::{SHA256, digest};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ureq::Agent;

pub const HEALTHY: u64 = 180_000;
const RECHECK: u64 = 60_000;
const REFUSED: u64 = 1_800_000;
const OFFLINE: u64 = 30_000;
const OFFLINE_RETRIES: u32 = 3;
const UNRECOGNIZED: u64 = 900_000;
const LIMITED_SECONDS: u64 = 300;

pub enum Outcome {
    Read(Value),
    Limited(u64),
    Refused(String),
    Offline(String),
    Unrecognized(String),
    Failed(String),
}

#[derive(Default)]
pub struct State {
    pub next: u64,
    failures: u32,
    offline: u32,
    refused: Option<(Vec<u8>, u64, String)>,
    pub card: Option<Value>,
}

impl State {
    fn keep(&mut self, id: &str, name: &str, error: &str) {
        let card = self
            .card
            .get_or_insert_with(|| json!({"id": id, "name": name, "windows": []}));
        card["error"] = error.into();
    }

    pub fn ask(
        &mut self,
        now: u64,
        (id, name): (&str, &str),
        healthy: u64,
        sign_in: impl FnOnce() -> Result<Option<String>, String>,
        fetch: impl FnOnce(&str) -> Outcome,
    ) {
        if now < self.next {
            return;
        }
        let token = match sign_in() {
            Ok(Some(token)) => token,
            Ok(None) => {
                self.card = None;
                self.next = now + healthy.min(RECHECK);
                return;
            }
            Err(why) => {
                self.keep(id, name, &why);
                self.next = now + RECHECK;
                return;
            }
        };
        let print = digest(&SHA256, token.as_bytes()).as_ref().to_vec();
        if let Some((refused, at, why)) = &self.refused
            && *refused == print
            && now.saturating_sub(*at) < REFUSED
        {
            let why = why.clone();
            self.keep(id, name, &why);
            self.next = now + RECHECK;
            return;
        }
        let outcome = fetch(&token);
        if !matches!(outcome, Outcome::Offline(_)) {
            self.offline = 0;
        }
        self.next = now
            + match outcome {
                Outcome::Read(card) => {
                    self.failures = 0;
                    self.card = Some(card);
                    healthy
                }
                Outcome::Limited(seconds) => {
                    self.failures += 1;
                    let wait = (seconds.min(3_600) + 5) * 1_000;
                    let wait = wait.max(backoff(self.failures));
                    self.keep(
                        id,
                        name,
                        &format!("{name} is limiting checks, so Slate waits before asking again"),
                    );
                    wait
                }
                Outcome::Refused(why) => {
                    self.keep(id, name, &why);
                    self.refused = Some((print, now, why));
                    RECHECK
                }
                Outcome::Offline(why) => {
                    self.offline += 1;
                    if self.offline > OFFLINE_RETRIES {
                        self.keep(id, name, &why);
                        self.failures += 1;
                        backoff(self.failures)
                    } else {
                        if self.card.is_none() {
                            self.keep(id, name, &why);
                        }
                        OFFLINE
                    }
                }
                Outcome::Unrecognized(why) => {
                    self.keep(id, name, &why);
                    UNRECOGNIZED
                }
                Outcome::Failed(why) => {
                    self.failures += 1;
                    self.keep(id, name, &why);
                    backoff(self.failures)
                }
            };
    }
}

fn backoff(failures: u32) -> u64 {
    (1_u64 << failures.clamp(1, 5).saturating_sub(1)).min(15) * 60_000
}

#[derive(Default)]
pub struct Sources(Mutex<HashMap<String, Arc<Mutex<State>>>>);

impl Sources {
    pub fn get(&self, key: &str) -> Arc<Mutex<State>> {
        self.0
            .lock()
            .unwrap()
            .entry(key.to_owned())
            .or_default()
            .clone()
    }
}

pub fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent("Slate")
        .http_status_as_error(false)
        .build()
        .into()
}

pub fn get_json(
    agent: &Agent,
    url: &str,
    token: &str,
    headers: &[(&str, &str)],
    name: &str,
) -> Result<Value, Outcome> {
    let mut request = agent
        .get(url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Accept", "application/json");
    for (key, value) in headers {
        request = request.header(*key, *value);
    }
    let mut reply = request
        .call()
        .map_err(|error| Outcome::Offline(format!("Could not reach {name}: {error}")))?;
    match reply.status().as_u16() {
        200..=299 => reply.body_mut().read_json().map_err(|_| unrecognized(name)),
        429 | 503 => Err(Outcome::Limited(
            reply
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok()?.parse().ok())
                .unwrap_or(LIMITED_SECONDS),
        )),
        401..=404 => Err(Outcome::Refused(format!(
            "{name} did not accept the sign-in"
        ))),
        status => Err(Outcome::Failed(format!(
            "{name} could not be read (HTTP {status})"
        ))),
    }
}

pub fn unrecognized(name: &str) -> Outcome {
    Outcome::Unrecognized(format!(
        "{name} sent a reply this version of Slate does not understand"
    ))
}

pub fn window(name: &str, used: f64, resets: Value, minutes: Option<u64>) -> Value {
    json!({"name": name, "used": (used * 10.).round() / 10., "resets": resets, "minutes": minutes})
}

pub fn span(minutes: u64) -> String {
    match minutes {
        10_080 => "Week".to_owned(),
        40_320..=44_640 => "Month".to_owned(),
        1_440 => "Day".to_owned(),
        minutes if minutes % 1_440 == 0 => format!("{} days", minutes / 1_440),
        minutes if minutes % 60 == 0 => format!("{} hours", minutes / 60),
        minutes => format!("{minutes} minutes"),
    }
}

pub fn iso_ms(text: &str) -> Option<u64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    let rest = text.get(19..)?;
    let zone = rest.find(['Z', '+', '-']).map(|at| &rest[at..]);
    let offset = match zone {
        Some(zone) if zone.len() >= 6 => {
            let minutes =
                zone.get(1..3)?.parse::<i64>().ok()? * 60 + zone.get(4..6)?.parse::<i64>().ok()?;
            if zone.starts_with('-') {
                -minutes
            } else {
                minutes
            }
        }
        _ => 0,
    };
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    u64::try_from((days * 86_400 + hour * 3_600 + (minute - offset) * 60 + second) * 1_000).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(state: &mut State, now: u64, token: &str, outcome: Outcome) -> bool {
        let mut asked = false;
        state.ask(
            now,
            ("a", "A"),
            HEALTHY,
            || Ok(Some(token.to_owned())),
            |_| {
                asked = true;
                outcome
            },
        );
        asked
    }

    #[test]
    fn a_provider_is_asked_no_more_often_than_it_allows() {
        let mut state = State::default();
        assert!(ask(
            &mut state,
            1_000,
            "t",
            Outcome::Read(json!({"windows": [1]}))
        ));
        assert!(!ask(&mut state, 100_000, "t", Outcome::Limited(0)));
        assert!(ask(&mut state, 181_000, "t", Outcome::Limited(900)));
        assert_eq!(state.next, 181_000 + 905_000);
        assert_eq!(state.card.as_ref().unwrap()["windows"][0], 1);
        assert!(state.card.as_ref().unwrap()["error"].is_string());
    }

    #[test]
    fn a_refused_sign_in_is_not_sent_again_until_it_changes() {
        let mut state = State::default();
        assert!(ask(
            &mut state,
            1_000,
            "old",
            Outcome::Refused("No".to_owned())
        ));
        assert!(!ask(
            &mut state,
            100_000,
            "old",
            Outcome::Failed(String::new())
        ));
        assert!(ask(
            &mut state,
            200_000,
            "new",
            Outcome::Failed(String::new())
        ));
        assert!(!ask(
            &mut state,
            230_000,
            "new",
            Outcome::Failed(String::new())
        ));
    }

    #[test]
    fn times_are_read_with_their_zone() {
        assert_eq!(iso_ms("1970-01-02T00:00:00Z"), Some(86_400_000));
        assert_eq!(iso_ms("1970-01-01T02:00:00.5+02:00"), Some(0));
        assert_eq!(iso_ms("2027-01-15T08:00:00+00:00"), Some(1_800_000_000_000));
        assert_eq!(iso_ms("soon"), None);
    }
}

#[cfg(test)]
pub mod fake {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    pub fn serve(replies: Vec<(u16, &'static str, String)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (status, headers, body) in replies {
                let mut stream = listener.accept().unwrap().0;
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap() > 0 && !line.ends_with("\r\n\r\n") {}
                let length = line
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")?
                            .trim()
                            .parse::<usize>()
                            .ok()
                    })
                    .unwrap_or_default();
                reader.read_exact(&mut vec![0; length]).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        url
    }
}
