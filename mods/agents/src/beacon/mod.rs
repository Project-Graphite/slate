pub mod client;

use crate::common::{agent_name, ago, now_ms};
use crate::local::BEACON;
use crate::requests::{self, Sheet};
use client::reduce;
use serde_json::{Value, json};
use slate_mod::{BANNERS, Mod, Slate};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const MOD: &str = "beacon";
const DECIDE: &str = "agents.decide";
const RETRY: Duration = Duration::from_secs(10);
const RECENT: u64 = 24 * 3_600_000;
const CLOSED: &str = "Beacon is not running on the PC";

const STATES: [(&str, &str, &str); 11] = [
    ("needs_permission", "Needs you", "Needs approval"),
    ("needs_answer", "Needs you", "Has a question"),
    ("needs_plan_approval", "Needs you", "Plan to approve"),
    ("needs_mcp_input", "Needs you", "Needs input"),
    ("error", "Needs you", "Failed"),
    ("stalled", "Needs you", "Stalled"),
    ("starting", "Working", "Starting"),
    ("working", "Working", "Working"),
    ("done", "Finished", "Finished"),
    ("idle", "Earlier", "Idle"),
    ("ended", "Earlier", "Ended"),
];

fn list<'a>(from: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    from[key].as_array().into_iter().flatten()
}

fn standing(session: &Value) -> (&'static str, &'static str) {
    STATES
        .iter()
        .find(|(state, ..)| session["state"] == *state)
        .map_or(("Earlier", "Idle"), |(_, head, label)| (head, label))
}

fn name(session: &Value) -> &str {
    session["title"]
        .as_str()
        .or_else(|| session["project"].as_str())
        .unwrap_or("Session")
}

fn found<'a>(state: &'a Value, id: &Value) -> Option<&'a Value> {
    list(state, "sessions")
        .chain(list(state, "hidden"))
        .find(|session| session["id"] == *id)
}

fn asker<'a>(state: &'a Value, request: &Value) -> &'a str {
    found(state, &request["session"]).map_or("Session", name)
}

fn row(session: &Value, now: u64) -> Value {
    let (head, label) = standing(session);
    let provider = session["provider"].as_str().unwrap_or_default();
    let count = |key: &str| session[key].as_u64().unwrap_or_default();
    let note = [
        Some(agent_name(provider).to_owned()),
        session["project"].as_str().map(str::to_owned),
        (count("tasks") > 0).then(|| format!("{} of {}", count("done"), count("tasks"))),
        (count("queued") > 0).then(|| format!("{} queued", count("queued"))),
        Some(ago(now.saturating_sub(count("at")))),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ");
    let (icon, tone) = match head {
        "Needs you" => (
            "bell",
            Some(if label == "Failed" {
                "danger"
            } else {
                "accent"
            }),
        ),
        "Working" => ("sparkle", None),
        "Finished" => ("check", None),
        _ => ("message", Some("muted")),
    };
    json!({
        "title": name(session),
        "sub": session["doing"].as_str().and_then(|doing| doing.lines().next()),
        "note": note,
        "value": if session["snoozedUntil"].is_null() { label.to_owned() } else { format!("{label}, snoozed") },
        "icon": icon,
        "tone": tone,
        "open": {"session": session["id"]},
        "of": {"agent": provider},
    })
}

fn view(state: &Value, now: u64) -> Value {
    let mut rows = Vec::new();
    for head in ["Needs you", "Working", "Finished", "Earlier"] {
        let mut under = Vec::new();
        if head == "Needs you" {
            under.extend(list(state, "requests").map(|request| {
                let mut row = requests::line(request, DECIDE, asker(state, request));
                if let Some(session) = found(state, &request["session"]) {
                    row["of"] = json!({"agent": session["provider"]});
                }
                row
            }));
        }
        under.extend(
            list(state, "sessions")
                .filter(|session| standing(session).0 == head)
                .filter(|session| {
                    matches!(head, "Needs you" | "Working")
                        || now.saturating_sub(session["at"].as_u64().unwrap_or_default()) < RECENT
                })
                .map(|session| row(session, now)),
        );
        if !under.is_empty() {
            rows.push(json!({"head": head}));
            rows.extend(under);
        }
    }
    let hidden = list(state, "hidden").collect::<Vec<_>>();
    if !hidden.is_empty() {
        rows.push(json!({"head": "Dismissed"}));
        rows.extend(hidden.into_iter().map(|session| row(session, now)));
    }
    let snoozed = state["snoozedUntil"]
        .as_u64()
        .is_some_and(|until| until > now);
    let mut buttons = Vec::new();
    if list(state, "sessions").any(|session| session["state"] == "done") {
        buttons.push(
            json!({"title": "Clear finished", "icon": "check", "press": {"act": "agents.clear"}}),
        );
    }
    buttons.push(if snoozed {
        json!({"title": "End snooze", "press": {"act": "agents.snooze", "minutes": 0}})
    } else {
        json!({"title": "Snooze 30 min", "press": {"act": "agents.snooze", "minutes": 30}})
    });
    buttons.push(json!({"title": "Beacon settings", "open": {"config": true}}));
    json!({
        "note": snoozed.then_some("Snoozed"),
        "empty": "No agent is doing anything",
        "rows": rows,
        "buttons": buttons,
        "now": list(state, "requests").next().is_some()
            || list(state, "sessions").any(|session| matches!(standing(session).0, "Needs you" | "Working")),
    })
}

fn session_view(state: &Value, id: &Value, detail: Result<Value, String>, now: u64) -> Value {
    let Some(session) = found(state, id) else {
        return json!({"rows": [{"text": "This session is no longer listed."}]});
    };
    let mut rows = vec![row(session, now)];
    if let Some(row) = rows[0].as_object_mut() {
        row.remove("open");
        row.remove("of");
    }
    rows.extend(
        list(state, "requests")
            .filter(|request| request["session"] == *id)
            .map(|request| requests::line(request, DECIDE, name(session))),
    );
    let mut buttons =
        vec![json!({"title": "About this session", "icon": "info", "open": {"about": id}})];
    match detail {
        Ok(detail) => {
            let provider = session["provider"].as_str().unwrap_or_default();
            rows.extend(crate::transcript::rows(
                &detail["messages"],
                agent_name(provider),
            ));
            rows.extend(
                list(&detail, "prompts")
                    .filter(|prompt| prompt["status"] != "delivered")
                    .map(|prompt| {
                        let cancel = (prompt["status"] == "queued").then(|| json!([{"title": "Cancel", "icon": "close", "press": {"act": "agents.cancel", "id": prompt["id"]}}]));
                        json!({
                            "title": prompt["text"],
                            "sub": prompt["reason"].as_str().unwrap_or("Goes in when this turn ends"),
                            "buttons": cancel,
                        })
                    }),
            );
            match detail["cannot"].as_str() {
                Some(why) => rows.push(json!({"text": why, "as": "quiet"})),
                None => rows.push(json!({"write": {
                    "hint": if standing(session).0 == "Working" { "Goes in when this turn ends" } else { "What should it do next" },
                    "lines": 6,
                    "send": "Send",
                    "press": {"act": "agents.prompt", "session": id},
                }})),
            }
        }
        Err(why) => rows.push(json!({"text": why, "as": "quiet"})),
    }
    if session["state"] == "done" {
        buttons.push(json!({"title": "Mark as seen", "icon": "check", "press": {"act": "agents.seen", "session": id}}));
    }
    json!({"title": name(session), "rows": rows, "buttons": buttons, "again": 3000})
}

fn about_view(state: &Value, id: &Value, detail: Result<Value, String>, now: u64) -> Value {
    let Some(session) = found(state, id) else {
        return json!({"rows": [{"text": "This session is no longer listed."}]});
    };
    let detail = detail.unwrap_or_default();
    let usage = &detail["usage"];
    let used = |key: &str| {
        usage[key]
            .as_u64()
            .filter(|used| *used > 0)
            .map(|used| used.to_string())
    };
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let mut rows = [
        ("Account", text(&session["account"])),
        ("Folder", text(&session["folder"])),
        ("Branch", text(&session["branch"])),
        ("Model", text(&session["model"])),
        ("Permission mode", text(&detail["mode"])),
        ("Context tokens", used("context_tokens")),
        ("Tokens in", used("input_tokens")),
        ("Tokens out", used("output_tokens")),
        ("Subagent tokens", used("subagent_tokens")),
        (
            "Cost",
            usage["reported_cost_usd"]
                .as_f64()
                .map(|cost| format!("${cost:.2}")),
        ),
    ]
    .into_iter()
    .filter_map(|(title, value)| Some(json!({"title": title, "sub": value?})))
    .collect::<Vec<_>>();
    let tasks = list(&detail, "tasks").collect::<Vec<_>>();
    if !tasks.is_empty() {
        let done = tasks.iter().filter(|task| task["done"] == true).count();
        rows.push(json!({"title": format!("Tasks, {done} of {} done", tasks.len()), "bar": done as f64 / tasks.len() as f64}));
        rows.extend(tasks.iter().map(|task| {
            json!({"title": task["subject"], "icon": if task["done"] == true { "check" } else { "clock" }})
        }));
    }
    let steps = list(&detail, "steps").collect::<Vec<_>>();
    if !steps.is_empty() {
        rows.push(json!({"head": "Activity, newest first"}));
        rows.extend(steps.iter().rev().map(|step| {
            json!({
                "title": step["label"],
                "note": if step["status"] == "running" { "now".to_owned() } else { ago(now.saturating_sub(step["at"].as_u64().unwrap_or_default())) },
                "tone": (step["status"] == "failed").then_some("danger"),
            })
        }));
    }
    let snooze = if session["snoozedUntil"].is_null() {
        json!({"title": "Snooze 30 min", "press": {"act": "agents.snooze", "session": id, "minutes": 30}})
    } else {
        json!({"title": "End snooze", "press": {"act": "agents.snooze", "session": id, "minutes": 0}})
    };
    let dismiss = if list(state, "hidden").any(|hidden| hidden["id"] == *id) {
        json!({"title": "Bring back", "icon": "refresh", "press": {"act": "agents.undismiss", "session": id}})
    } else {
        json!({"title": "Dismiss", "icon": "close", "press": {"act": "agents.dismiss", "session": id}})
    };
    json!({"title": "About this session", "rows": rows, "buttons": [snooze, dismiss]})
}

fn config_view(state: &Value) -> Value {
    let choice = |title: &str, key: &str, choices: &[(&str, Value)]| {
        let value = choices
            .iter()
            .find(|(_, value)| *value == state[key])
            .map(|(said, _)| *said);
        let buttons = choices
            .iter()
            .map(|(said, value)| {
                let mut press = json!({"act": "agents.config"});
                press[key] = value.clone();
                json!({"title": said, "press": press, "strong": *value == state[key]})
            })
            .collect::<Vec<_>>();
        json!({"title": title, "value": value, "buttons": buttons})
    };
    json!({"title": "Beacon settings", "again": 2000, "rows": [
        choice("Call a quiet session stalled after", "stallMinutes", &[("5 min", 5.into()), ("10 min", 10.into()), ("20 min", 20.into()), ("30 min", 30.into())]),
        choice("Clear a finished session after", "clearMinutes", &[("Never", 0.into()), ("5 min", 5.into()), ("10 min", 10.into()), ("30 min", 30.into()), ("60 min", 60.into())]),
        choice("Answer sessions nobody is watching", "unattended", &[("No", false.into()), ("Yes", true.into())]),
    ]})
}

struct Beacon {
    latest: Arc<Mutex<Value>>,
}

impl Beacon {
    fn open(&self, with: &Value) -> Value {
        let state = self.latest.lock().unwrap().clone();
        let detail =
            |id: &Value| client::act(&BEACON, &json!({"act": "agents.detail", "session": id}));
        if !with["session"].is_null() {
            return session_view(&state, &with["session"], detail(&with["session"]), now_ms());
        }
        if !with["about"].is_null() {
            return about_view(&state, &with["about"], detail(&with["about"]), now_ms());
        }
        if with["config"] == true {
            return config_view(&state);
        }
        let Some(card) = list(&state, "requests").find(|card| card["id"] == with["request"]) else {
            return requests::gone();
        };
        match client::act(&BEACON, &json!({"act": "agents.request", "id": card["id"]})) {
            Ok(body) => Sheet {
                card,
                blocks: body["blocks"].as_array().map_or(&[], Vec::as_slice),
                always: &body["always"],
                act: DECIDE,
                name: asker(&state, card),
                deny_with_words: true,
            }
            .view(now_ms()),
            Err(why) => json!({"problem": why}),
        }
    }
}

impl Mod for Beacon {
    fn asked(&self, what: &str, message: &Value) -> Result<Value, String> {
        match what {
            "open" => Ok(self.open(&message["with"])),
            "press" => {
                let act = requests::pressed(message)?;
                let said = client::act(&BEACON, &act)?;
                let close = matches!(
                    act["act"].as_str(),
                    Some("agents.decide" | "agents.dismiss" | "agents.undismiss")
                );
                Ok(json!({"say": said, "close": close}))
            }
            "check" => BEACON
                .reach()
                .map(|()| "Beacon is running".into())
                .map_err(|_| CLOSED.to_owned()),
            "off" => Ok(Value::Null),
            _ => Err(format!("Beacon cannot {what}")),
        }
    }
}

fn run(slate: &Slate, latest: &Mutex<Value>) -> ! {
    let mut asking = Vec::new();
    let mut ask = |notices: Vec<Value>| {
        if notices != asking {
            slate.asking(&notices);
            asking = notices;
        }
    };
    loop {
        slate.wait_shown(&["sessions", BANNERS]);
        let followed = BEACON.follow(
            || slate.shows("sessions") || slate.shows(BANNERS),
            |snapshot| {
                let state = reduce(snapshot);
                slate.show("sessions", view(&state, now_ms()));
                ask(list(&state, "requests")
                    .map(|request| requests::notice(MOD, request, DECIDE, asker(&state, request)))
                    .collect());
                *latest.lock().unwrap() = state;
            },
        );
        ask(Vec::new());
        if followed.is_err() {
            slate.show("sessions", json!({"problem": CLOSED}));
            thread::sleep(RETRY);
        }
    }
}

pub fn start(slate: Arc<Slate>) -> Arc<dyn Mod> {
    let latest = Arc::<Mutex<Value>>::default();
    let (following, kept) = (slate.clone(), latest.clone());
    thread::spawn(move || run(&following, &kept));
    Arc::new(Beacon { latest })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Value {
        reduce(&json!({
            "pending": [{"id": 7, "session_id": "b", "kind": "tool", "tool_name": "Bash", "preview": "git push", "expires_ms": 9}],
            "sessions": [
                {"session_id": "a", "provider": "claude", "state": "done", "last_event_ms": 0, "display_title": "A"},
                {"session_id": "b", "provider": "claude", "state": "needs_permission", "last_event_ms": 0, "display_title": "B"}
            ]
        }))
    }

    #[test]
    fn requests_and_sessions_are_listed_by_what_they_need() {
        let view = view(&state(), 60_000);
        assert_eq!(
            view["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["head"]
                    .as_str()
                    .or_else(|| row["title"].as_str())
                    .unwrap())
                .collect::<Vec<_>>(),
            ["Needs you", "Wants to use Bash", "B", "Finished", "A"]
        );
        assert_eq!(view["now"], true);
        assert_eq!(view["rows"][1]["note"], "B");
        assert_eq!(
            view["rows"][1]["buttons"][0]["press"]["act"],
            "agents.decide"
        );
        assert_eq!(view["rows"][2]["value"], "Needs approval");
        assert_eq!(view["buttons"][0]["title"], "Clear finished");
    }

    #[test]
    fn a_session_takes_a_prompt_only_when_it_can() {
        let id = json!("a");
        let ready = session_view(
            &state(),
            &id,
            Ok(json!({"cannot": null, "messages": [{"mine": true, "text": "go"}]})),
            0,
        );
        assert_eq!(ready["rows"][1]["text"], "You");
        assert_eq!(ready["rows"][3]["write"]["press"]["act"], "agents.prompt");
        let ended = session_view(
            &state(),
            &id,
            Ok(json!({"cannot": "This session has ended"})),
            0,
        );
        assert_eq!(ended["rows"][1]["text"], "This session has ended");
        assert_eq!(
            config_view(&json!({"stallMinutes": 10}))["rows"][0]["value"],
            "10 min"
        );
    }
}
