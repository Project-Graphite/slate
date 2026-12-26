mod calendar;
#[cfg(test)]
mod fake;
mod notes;
mod when;

use calendar::Strata;
use serde_json::{Value, json};
use slate_mod::{Mod, Slate};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use when::day_from_today;

const REFRESHED: Duration = Duration::from_secs(4 * 60);
const UNCONNECTED: &str = "Add your Strata access token in Slate on the PC, under Mods";

struct Kept {
    slate: Arc<Slate>,
    nudge: Sender<()>,
    problem: Mutex<String>,
    seen: Mutex<HashMap<String, Value>>,
    refreshed: Mutex<Option<Instant>>,
}

impl Kept {
    fn new(slate: Arc<Slate>) -> (Arc<Self>, Receiver<()>) {
        let (nudge, nudged) = channel();
        let kept = Self {
            slate,
            nudge,
            problem: Mutex::default(),
            seen: Mutex::default(),
            refreshed: Mutex::default(),
        };
        (Arc::new(kept), nudged)
    }

    fn keeping(&self) -> bool {
        self.slate.on("notes") && !self.slate.setting("token").is_empty()
    }

    fn watch(&self) {
        let topics: &[(&str, u64)] = if self.keeping() {
            &[("notes", 1_000), ("habits", 1_000)]
        } else {
            &[]
        };
        self.slate.watch(topics);
    }

    fn range(&self, strata: &Strata, message: &Value) -> Result<Value, String> {
        let (from, to) = (
            calendar::day(message, "from")?,
            calendar::day(message, "to")?,
        );
        let mut refreshed = self.refreshed.lock().unwrap();
        if refreshed.is_none_or(|at| at.elapsed() >= REFRESHED) {
            if let Err(refused) = strata.refresh() {
                eprintln!("calendar: Strata kept its last copy: {}", refused.why);
            }
            *refreshed = Some(Instant::now());
        }
        drop(refreshed);
        Ok(json!({
            "events": strata.agenda(from, to)?,
            "followed": strata.followed()?,
            "google": strata.google()?,
            "writable": strata.writable(),
        }))
    }
}

impl Mod for Kept {
    fn asked(&self, what: &str, message: &Value) -> Result<Value, String> {
        let strata = Strata::of(&self.slate).ok_or(UNCONNECTED);
        match what {
            "range" => self.range(&strata?, message),
            "look" => strata?.look(&message["message"]),
            "act" => strata?.act(&message["message"]).map(Value::from),
            "check" => {
                let said = strata?.check(&day_from_today(-37), &day_from_today(45))?;
                let problem = self.problem.lock().unwrap();
                Ok(if self.keeping() && !problem.is_empty() {
                    format!("{said}. Notes and habits: {problem}")
                } else {
                    said
                }
                .into())
            }
            _ => Err(format!("Strata cannot {what}")),
        }
    }

    fn told(&self, topic: &str, value: &Value) {
        let part = value[topic].clone();
        if self
            .seen
            .lock()
            .unwrap()
            .insert(topic.to_owned(), part.clone())
            != Some(part)
        {
            let _ = self.nudge.send(());
        }
    }

    fn settings_changed(&self) {
        self.problem.lock().unwrap().clear();
        *self.refreshed.lock().unwrap() = None;
        self.watch();
        let _ = self.nudge.send(());
    }
}

fn main() {
    slate_mod::run(|slate| {
        let (kept, nudged) = Kept::new(slate);
        kept.watch();
        let syncing = kept.clone();
        thread::spawn(move || notes::run(&syncing, &nudged));
        kept
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Pad;

    const ID: &str = "11111111-2222-3333-4444-555555555555";

    fn kept(settings: Value) -> (Arc<Kept>, Receiver<()>, Pad) {
        let pad = Pad::new(json!({"settings": settings}));
        let (kept, nudged) = Kept::new(pad.slate.clone());
        (kept, nudged, pad)
    }

    fn connected(address: &str) -> Value {
        json!({"token": "strata_pat_test", "address": address})
    }

    #[test]
    fn a_range_is_answered_with_what_slate_reads_and_refreshed_only_now_and_then() {
        let listed = || {
            [
                fake::ok(r#"[{"kind":"task","title":"Water","spaceId":"s"}]"#),
                fake::ok(r#"[{"id":"f","name":"Team"}]"#),
                fake::ok(
                    r#"{"calendars":[{"id":"a","name":"Mine","writable":true,"synced":true}]}"#,
                ),
                (404, "", "{}".to_owned()),
            ]
        };
        let mut replies = vec![fake::ok("{}")];
        replies.extend(listed());
        replies.extend(listed());
        let (address, heard) = fake::server(replies);
        let (kept, _, _) = kept(connected(&address));
        let ask = json!({"from": "2026-12-01", "to": "2026-12-31"});
        let found = kept.asked("range", &ask).unwrap();
        assert_eq!(found["events"], json!([{"kind": "task", "title": "Water"}]));
        assert_eq!(found["followed"][0]["name"], "Team");
        assert_eq!(found["google"][0]["id"], "a");
        assert_eq!(found["writable"], true);
        kept.asked("range", &ask).unwrap();
        let heard = heard.lock().unwrap();
        assert!(heard[0].starts_with("POST /api/v1/me/calendars/refresh "));
        assert!(heard[1].starts_with("GET /api/v1/agenda?from=2026-12-01&to=2026-12-31 "));
        assert_eq!(heard.len(), 9);
    }

    #[test]
    fn one_item_is_looked_at_and_changed_by_the_message_the_device_sent() {
        let item = r#"{"title":"Old","trashedAt":"2026-12-22T10:00:00Z"}"#;
        let (address, heard) = fake::server(vec![
            fake::ok(r#"{"title":"Review","ownerId":"o"}"#),
            (204, "", String::new()),
            fake::ok(item),
        ]);
        let (kept, _, _) = kept(connected(&address));
        let look = json!({"message": {"act": "agenda.details", "kind": "event", "id": ID}});
        assert_eq!(
            kept.asked("look", &look).unwrap(),
            json!({"title": "Review", "page": format!("{address}/events/{ID}")})
        );
        let act = json!({"message": {"act": "agenda.delete", "id": ID}});
        assert_eq!(
            kept.asked("act", &act).unwrap(),
            "“Old” is in Strata's trash"
        );
        assert_eq!(heard.lock().unwrap().len(), 3);
    }

    #[test]
    fn check_says_how_it_stands_with_the_notes() {
        let (address, _) = fake::server(vec![fake::ok("[]"), (404, "", "{}".to_owned())]);
        let mut settings = connected(&address);
        settings["notes"] = true.into();
        let (kept, _, _) = kept(settings);
        *kept.problem.lock().unwrap() = "Strata did not list its notes".to_owned();
        assert_eq!(
            kept.asked("check", &json!({})).unwrap(),
            "Connected. 0 entries read, and changes work. Notes and habits: Strata did not list its notes"
        );
    }

    #[test]
    fn without_a_key_nothing_is_asked_of_strata() {
        let (kept, _, pad) = kept(json!({"notes": true, "address": "http://127.0.0.1:9"}));
        for what in ["range", "look", "act", "check"] {
            assert_eq!(kept.asked(what, &json!({})).unwrap_err(), UNCONNECTED);
        }
        assert!(!kept.keeping());
        kept.watch();
        assert_eq!(pad.watched(), [json!({})]);
    }

    #[test]
    fn notes_are_watched_only_while_switched_on_and_only_a_change_starts_a_pass() {
        let mut settings = connected("http://127.0.0.1:9");
        let (off, _, pad) = kept(settings.clone());
        off.watch();
        assert_eq!(pad.watched(), [json!({})]);
        settings["notes"] = true.into();
        let (on, nudged, pad) = kept(settings);
        on.watch();
        assert_eq!(pad.watched(), [json!({"habits": 1000, "notes": 1000})]);
        on.told("habits", &json!({"habits": [], "water": 1}));
        on.told("habits", &json!({"habits": [], "water": 2}));
        assert_eq!(nudged.try_iter().count(), 1);
    }
}
