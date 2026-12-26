use crate::common::{agent_name, ago, now_ms};
use crate::limits;
use crate::local::{App, LATTICE};
use serde_json::{Value, json};
use slate_mod::{Mod, Slate};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const RETRY: Duration = Duration::from_secs(10);
const RECENT: u64 = 24 * 3_600_000;
const CLOSED: &str = "Lattice is not open on the PC";
const WIDGETS: [&str; 3] = ["sessions", "tokens", "limits"];
const TOKEN_AGENTS: [&str; 3] = ["claude", "codex", "antigravity"];

fn act(app: &App, message: &Value) -> Result<&'static str, String> {
    let (said, request) = match message["act"].as_str() {
        Some("lattice.open") => (
            if message["resume"] == true {
                "Continued in Lattice"
            } else {
                "Open in Lattice"
            },
            json!({"op": "open", "id": message["id"], "resume": message["resume"]}),
        ),
        Some("lattice.start") => (
            "Started in Lattice",
            json!({"op": "start", "agent": message["agent"], "folder": message["folder"]}),
        ),
        _ => return Err("unknown Lattice action".to_owned()),
    };
    app.ask(&request).map(|_| said)
}

fn list<'a>(from: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    from[key].as_array().into_iter().flatten()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn standing(session: &Value) -> &'static str {
    match session["state"].as_str() {
        Some("Needs you" | "Failed" | "Stalled") => "Needs you",
        Some("Working") => "Working",
        Some("Finished") => "Finished",
        _ => "Earlier",
    }
}

fn folder_name(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(path)
}

fn row(session: &Value, now: u64) -> Value {
    let agent = text(&session["agent"]);
    let state = session["state"]
        .as_str()
        .unwrap_or(if session["pinned"] == true {
            "Pinned"
        } else {
            "Past"
        });
    let note = [
        Some(agent_name(agent).to_owned()),
        session["folder"]
            .as_str()
            .map(|folder| folder_name(folder).to_owned()),
        Some(ago(
            now.saturating_sub(session["at"].as_u64().unwrap_or_default())
        )),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ");
    let (icon, tone) = match standing(session) {
        "Needs you" => (
            "bell",
            Some(if state == "Failed" {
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
        "title": session["title"],
        "sub": session["doing"],
        "note": note,
        "value": state,
        "icon": icon,
        "tone": tone,
        "open": {"session": session["id"]},
        "of": {"agent": agent},
    })
}

fn sessions_view(state: &Value, now: u64) -> Value {
    let mut rows = Vec::new();
    for head in ["Needs you", "Working", "Finished", "Earlier"] {
        let under = list(state, "sessions")
            .filter(|session| standing(session) == head)
            .filter(|session| {
                matches!(head, "Needs you" | "Working")
                    || now.saturating_sub(session["at"].as_u64().unwrap_or_default()) < RECENT
            })
            .map(|session| row(session, now))
            .collect::<Vec<_>>();
        if !under.is_empty() {
            rows.push(json!({"head": head}));
            rows.extend(under);
        }
    }
    json!({
        "empty": "No session in the last day",
        "rows": rows,
        "buttons": [{"title": "New session", "icon": "plus", "open": {"new": true}}],
        "now": list(state, "sessions").any(|session| matches!(standing(session), "Needs you" | "Working")),
    })
}

fn session_view(state: &Value, id: &Value, now: u64) -> Value {
    let Some(session) = list(state, "sessions").find(|session| session["id"] == *id) else {
        return json!({"rows": [{"text": "This session is no longer listed."}]});
    };
    let mut rows = vec![row(session, now)];
    if let Some(row) = rows[0].as_object_mut() {
        row.remove("open");
        row.remove("of");
        row.remove("sub");
    }
    for (title, key) in [
        ("Folder", "folder"),
        ("Branch", "branch"),
        ("Model", "model"),
    ] {
        if session[key].is_string() {
            rows.push(json!({"title": title, "sub": session[key]}));
        }
    }
    if session["doing"].is_string() {
        rows.push(json!({"text": session["doing"], "as": "markdown"}));
    }
    let open = |title: &str, resume: bool| json!({"title": title, "icon": if resume { "play" } else { "monitor" }, "strong": resume, "press": {"act": "lattice.open", "id": id, "resume": resume}});
    let mut buttons = vec![open("Open in Lattice", false)];
    if session["resumable"] == true || session["state"].is_string() {
        buttons.push(open("Continue in Lattice", true));
    }
    json!({"title": session["title"], "rows": rows, "buttons": buttons, "again": 5000})
}

fn new_view(state: &Value) -> Value {
    let choose =
        |id: &str, from: Vec<Value>| json!({"choose": {"id": id, "many": false, "from": from}});
    json!({"title": "New session", "rows": [
        {"text": "Agent", "as": "quiet"},
        choose("agent", list(state, "agents").map(|agent| json!({"id": agent, "title": agent_name(text(agent))})).collect()),
        {"text": "Folder", "as": "quiet"},
        choose("folder", list(state, "folders").map(|folder| json!({"id": folder, "title": folder_name(text(folder)), "sub": folder})).collect()),
        {"text": "Type the first prompt in Lattice once it opens", "as": "quiet"},
    ], "buttons": [{"title": "Start on the PC", "icon": "play", "strong": true, "press": {"act": "lattice.start"}}]})
}

fn counted(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..1_000_000 => format!("{:.1}K", tokens as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1}M", tokens as f64 / 1e6),
        _ => format!("{:.2}B", tokens as f64 / 1e9),
    }
}

fn days(state: &Value) -> Vec<[u64; 3]> {
    list(state, "days")
        .map(|day| std::array::from_fn(|agent| day[agent].as_u64().unwrap_or_default()))
        .collect()
}

fn back(back: usize) -> String {
    match back {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        back => format!("{back} days ago"),
    }
}

fn amount(title: &str, count: u64, of: u64) -> Value {
    json!({"title": title, "value": counted(count), "bar": count as f64 / of.max(1) as f64})
}

fn by_agent(day: [u64; 3], of: u64) -> impl Iterator<Item = Value> {
    TOKEN_AGENTS
        .iter()
        .zip(day)
        .map(move |(agent, count)| amount(agent_name(agent), count, of))
}

fn tokens_view(state: &Value) -> Value {
    let days = days(state);
    let sum = |days: &[[u64; 3]]| days.iter().flatten().sum::<u64>();
    let total = sum(&days);
    if total == 0 {
        return json!({"empty": "Nothing was used in the last 30 days", "rows": []});
    }
    let last = |count: usize| sum(&days[days.len().saturating_sub(count)..]);
    let bars = days
        .iter()
        .enumerate()
        .map(|(at, day)| {
            let tokens = day.iter().sum::<u64>();
            json!({
                "name": back(days.len() - 1 - at),
                "value": tokens as f64 / 1e6,
                "said": counted(tokens),
                "open": {"day": at},
            })
        })
        .collect::<Vec<_>>();
    let thirty = std::array::from_fn(|agent| days.iter().map(|day| day[agent]).sum());
    let mut rows = vec![
        json!({"numbers": [
            {"name": "Today", "value": counted(last(1))},
            {"name": "7 days", "value": counted(last(7))},
            {"name": "30 days", "value": counted(total)},
        ]}),
        json!({"bars": bars}),
        json!({"head": "By agent, 30 days"}),
    ];
    rows.extend(by_agent(thirty, total));
    let models = list(state, "models").collect::<Vec<_>>();
    if let Some(most) = models.first() {
        rows.push(json!({"head": "By model, 30 days"}));
        rows.extend(models.iter().map(|model| {
            let mut row = amount(
                text(&model["name"]),
                model["tokens"].as_u64().unwrap_or_default(),
                most["tokens"].as_u64().unwrap_or_default(),
            );
            row["open"] = json!({"model": model["name"], "agent": model["agent"]});
            row
        }));
    }
    json!({"rows": rows})
}

fn day_view(state: &Value, at: usize) -> Value {
    let days = days(state);
    let Some(day) = days.get(at).copied() else {
        return json!({"rows": [{"text": "That day is no longer listed."}]});
    };
    let total = day.iter().sum::<u64>();
    let average = days.iter().flatten().sum::<u64>() / days.len() as u64;
    let mut rows =
        vec![json!({"text": format!("A day uses {} on average", counted(average)), "as": "quiet"})];
    rows.extend(by_agent(day, total));
    json!({"title": format!("{}: {}", back(days.len() - 1 - at), counted(total)), "rows": rows})
}

fn model_view(state: &Value, with: &Value) -> Value {
    let Some(model) = list(state, "models")
        .find(|model| model["name"] == with["model"] && model["agent"] == with["agent"])
    else {
        return json!({"rows": [{"text": "This model is no longer listed."}]});
    };
    let days = days(state);
    let agent = text(&model["agent"]);
    let tokens = model["tokens"].as_u64().unwrap_or_default();
    let of_agent = TOKEN_AGENTS
        .iter()
        .position(|known| *known == agent)
        .map_or(0, |at| days.iter().map(|day| day[at]).sum());
    json!({"title": model["name"], "rows": [
        {"text": format!("{}, {} in 30 days", agent_name(agent), counted(tokens)), "as": "quiet"},
        amount(&format!("Share of {}", agent_name(agent)), tokens, of_agent),
        amount("Share of everything", tokens, days.iter().flatten().sum()),
        {"text": format!("About {} a day", counted(tokens / days.len().max(1) as u64)), "as": "quiet"},
    ]})
}

fn plans(state: &Value) -> Vec<Value> {
    list(state, "limits")
        .map(|plan| {
            let name = text(&plan["name"]);
            let agent = match name.split(',').next().unwrap_or_default() {
                "Claude Code" => "claude",
                "Codex" => "codex",
                _ => "antigravity",
            };
            json!({
                "id": agent,
                "name": name.replacen("Claude Code", "Claude", 1),
                "windows": plan["windows"],
            })
        })
        .collect()
}

struct Lattice {
    latest: Arc<Mutex<Value>>,
}

impl Mod for Lattice {
    fn asked(&self, what: &str, message: &Value) -> Result<Value, String> {
        let with = &message["with"];
        match what {
            "open" => {
                let state = self.latest.lock().unwrap();
                Ok(if let Some(at) = with["day"].as_u64() {
                    day_view(&state, at as usize)
                } else if with["model"].is_string() {
                    model_view(&state, with)
                } else if with["new"] == true {
                    new_view(&state)
                } else {
                    session_view(&state, &with["session"], now_ms())
                })
            }
            "press" => {
                let mut wanted = with.clone();
                if wanted["act"] == "lattice.start" {
                    for key in ["agent", "folder"] {
                        wanted[key] = message["chosen"][key][0].clone();
                        if wanted[key].is_null() {
                            return Err("Choose an agent and a folder first".to_owned());
                        }
                    }
                }
                let said = act(&LATTICE, &wanted)?;
                Ok(json!({"say": said, "close": true}))
            }
            "check" => LATTICE
                .reach()
                .map(|()| "Lattice is open".into())
                .map_err(|_| CLOSED.to_owned()),
            "off" => Ok(Value::Null),
            _ => Err(format!("Lattice cannot {what}")),
        }
    }
}

fn run(slate: &Slate, latest: &Mutex<Value>) -> ! {
    loop {
        slate.wait_shown(&WIDGETS);
        let followed = LATTICE.follow(
            || WIDGETS.iter().any(|widget| slate.shows(widget)),
            |state| {
                slate.show("sessions", sessions_view(state, now_ms()));
                slate.show("tokens", tokens_view(state));
                slate.show(
                    "limits",
                    json!({"empty": "Lattice has no plan limits yet", "rows": limits::rows(&plans(state), now_ms())}),
                );
                latest.lock().unwrap().clone_from(state);
            },
        );
        if followed.is_err() {
            for widget in WIDGETS {
                slate.show(widget, json!({"problem": CLOSED}));
            }
            thread::sleep(RETRY);
        }
    }
}

pub fn start(slate: Arc<Slate>) -> Arc<dyn Mod> {
    let latest = Arc::<Mutex<Value>>::default();
    let kept = latest.clone();
    thread::spawn(move || run(&slate, &kept));
    Arc::new(Lattice { latest })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::fake;

    fn state() -> Value {
        json!({
            "sessions": [
                {"id": "a", "agent": "claude", "title": "Fix it", "folder": "C:\\work\\shop", "state": "Working", "at": 0},
                {"id": "b", "agent": "codex", "title": "Old", "at": 0, "resumable": false}
            ],
            "agents": ["claude"],
            "folders": ["C:\\work\\shop"],
            "days": [[0, 0, 0], [1500, 500, 0]],
            "models": [{"agent": "claude", "name": "m-1", "tokens": 1500}],
            "limits": [{"name": "Claude Code, work", "windows": [{"name": "Week", "used": 5.0, "resets": null}]}]
        })
    }

    #[test]
    fn sessions_tokens_and_limits_become_views() {
        let now = 25 * 3_600_000;
        let sessions = sessions_view(&state(), now);
        assert_eq!(sessions["rows"].as_array().unwrap().len(), 2);
        assert_eq!(sessions["rows"][1]["note"], "Claude Code, shop, 1 d ago");
        assert_eq!(sessions["now"], true);
        assert_eq!(
            session_view(&state(), &json!("b"), now)["buttons"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let tokens = tokens_view(&state());
        assert_eq!(tokens["rows"][0]["numbers"][0]["value"], "2.0K");
        assert_eq!(tokens["rows"][1]["bars"][0]["name"], "Yesterday");
        assert_eq!(day_view(&state(), 1)["title"], "Today: 2.0K");
        assert_eq!(
            model_view(&state(), &json!({"model": "m-1", "agent": "claude"}))["rows"][1]["bar"],
            1.0
        );
        let limits = limits::rows(&plans(&state()), now);
        assert_eq!(limits[0]["head"], "Claude, work");
        assert_eq!(limits[1]["of"], json!({"agent": "claude"}));
        assert_eq!(
            new_view(&state())["rows"][3]["choose"]["from"][0]["title"],
            "shop"
        );
    }

    #[test]
    fn a_session_is_started_only_with_an_agent_and_a_folder() {
        let lattice = Lattice {
            latest: Arc::default(),
        };
        let press = json!({"with": {"act": "lattice.start"}, "chosen": {"agent": ["claude"]}});
        assert_eq!(
            lattice.asked("press", &press).unwrap_err(),
            "Choose an agent and a folder first"
        );
    }

    #[test]
    fn a_start_reaches_lattice() {
        let requests = fake::serve(&fake::LATTICE, |_| json!({"ok": true}));
        let start = json!({"act": "lattice.start", "agent": "claude", "folder": "C:\\work"});
        assert_eq!(act(&fake::LATTICE, &start), Ok("Started in Lattice"));
        assert_eq!(
            requests.recv().unwrap(),
            json!({"op": "start", "agent": "claude", "folder": "C:\\work"})
        );
        fake::clear(&fake::LATTICE);
    }
}
