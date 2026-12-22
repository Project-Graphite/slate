use super::files::{self, Cache, millis, parsed};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Default)]
struct Events {
    open: bool,
    asking: bool,
    tool: Option<String>,
    since: Option<u64>,
}

fn line(events: &mut Events, line: &str) {
    let Some(record) = parsed(line) else { return };
    match record["type"].as_str() {
        Some("turn_started") => {
            events.open = true;
            events.asking = false;
            events.since = millis(&record["ts"]);
        }
        Some("turn_ended") => *events = Events::default(),
        Some("phase_changed") => {
            events.open = true;
            events.asking = record["phase"] == "permission_prompt";
        }
        Some("tool_started" | "tool_completed") => {
            events.asking = false;
            events.tool = text(&record["tool_name"]);
        }
        _ => {}
    }
}

fn session(
    cache: &mut Cache,
    home: &Home,
    folder: &Path,
    live: &Value,
    now: u64,
) -> Option<Session> {
    let written = ["signals.json", "usage.json", "summary.json", "events.jsonl"]
        .iter()
        .filter_map(|name| files::stamp(&folder.join(name)))
        .map(|stamp| stamp.at)
        .max()
        .filter(|at| now.saturating_sub(*at) <= WINDOW)?;
    let id = files::name(folder).to_owned();
    let summary = files::json(&folder.join("summary.json")).unwrap_or_default();
    let usage = files::json(&folder.join("usage.json")).unwrap_or_default();
    let events = cache
        .follow(&folder.join("events.jsonl"), line)
        .unwrap_or_default();
    let running = live.as_array().into_iter().flatten().any(|row| {
        row["session_id"] == id.as_str()
            && row["pid"].as_u64().is_some_and(|pid| home.alive(pid, None))
    });
    let session = Session {
        provider: "grok",
        id,
        title: text(&summary["generated_title"]).or_else(|| text(&summary["session_summary"])),
        folder: text(&summary["info"]["cwd"]),
        model: text(&usage["session"]["primaryModelId"])
            .or_else(|| text(&summary["current_model_id"])),
        state: if events.open && events.asking && running {
            State::Waiting
        } else if events.open {
            State::Working
        } else {
            State::Idle
        },
        tool: events.tool,
        at: millis(&summary["last_active_at"])
            .unwrap_or_default()
            .max(written),
        since: events.since,
        tokens: usage["session"]["totalTokens"].as_u64(),
        ..Session::default()
    };
    Some(session.quiet_after(now, BUSY))
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let root = home.or("GROK_HOME", ".grok");
    let sessions = root.join("sessions");
    let folders = cache.listed(&sessions, now, u64::MAX, || files::under(&sessions, 2));
    let live = files::json(&root.join("active_sessions.json")).unwrap_or_default();
    folders
        .iter()
        .filter_map(|folder| session(cache, home, folder, &live, now))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use crate::server::now_ms;

    #[test]
    fn a_permission_prompt_of_a_live_process_is_waiting() {
        let folder = Folder::new("grok");
        folder.write(
            r".grok\sessions\p\g1\summary.json",
            r#"{"info":{"cwd":"/w/site"},"current_model_id":"grok-x"}"#,
        );
        folder.write(
            r".grok\sessions\p\g1\events.jsonl",
            "{\"type\":\"turn_started\"}\n{\"type\":\"phase_changed\",\"phase\":\"permission_prompt\"}\n",
        );
        folder.write(
            r".grok\active_sessions.json",
            r#"[{"session_id":"g1","pid":1}]"#,
        );
        let home = Home::made_up(&folder.0);
        assert_eq!(
            read(&mut Cache::default(), &home, now_ms())[0].state,
            State::Working
        );
        let mut home = home;
        home.distro = None;
        folder.write(
            r".grok\active_sessions.json",
            &format!(r#"[{{"session_id":"g1","pid":{}}}]"#, std::process::id()),
        );
        let live = files::json(&folder.0.join(r".grok\active_sessions.json")).unwrap();
        let found = session(
            &mut Cache::default(),
            &home,
            &folder.0.join(r".grok\sessions\p\g1"),
            &live,
            now_ms(),
        )
        .unwrap();
        assert_eq!(
            (found.state, found.model.as_deref()),
            (State::Waiting, Some("grok-x"))
        );
    }
}
