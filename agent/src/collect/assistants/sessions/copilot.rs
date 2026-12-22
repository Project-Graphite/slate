use super::files::{self, Cache, millis, parsed};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};

#[derive(Clone, Default)]
struct Events {
    folder: Option<String>,
    branch: Option<String>,
    model: Option<String>,
    first: Option<String>,
    words: Option<String>,
    tool: Option<String>,
    open: bool,
    since: Option<u64>,
    tokens: u64,
}

fn line(events: &mut Events, line: &str) {
    let Some(record) = parsed(line) else { return };
    let data = &record["data"];
    match record["type"].as_str() {
        Some("session.start" | "session.resume") => {
            events.folder = text(&data["context"]["cwd"]).or_else(|| events.folder.take());
            events.branch = text(&data["context"]["branch"]).or_else(|| events.branch.take());
            events.model = text(&data["selectedModel"]).or_else(|| events.model.take());
        }
        Some("session.model_change") => events.model = text(&data["newModel"]),
        Some("user.message") => {
            events.first = events.first.take().or_else(|| text(&data["content"]));
            events.open = true;
            events.since = millis(&record["timestamp"]);
        }
        Some("assistant.turn_start") => events.open = true,
        Some("assistant.message") => {
            events.words = text(&data["content"]).or_else(|| events.words.take());
            events.tokens += data["outputTokens"].as_u64().unwrap_or_default();
        }
        Some("tool.execution_start") => events.tool = text(&data["toolName"]),
        Some("assistant.turn_end" | "abort" | "session.shutdown") => {
            events.open = false;
            events.tool = None;
        }
        _ => {}
    }
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let states = home.or("COPILOT_HOME", ".copilot").join("session-state");
    let logs = cache.listed(&states, now, WINDOW, || {
        files::entries(&states)
            .iter()
            .map(|folder| folder.join("events.jsonl"))
            .collect()
    });
    logs.iter()
        .filter_map(|log| {
            let written = files::fresh(log, now, WINDOW)?.at;
            let events = cache.follow(log, line)?;
            let session = Session {
                provider: "copilot",
                id: files::name(log.parent()?).to_owned(),
                title: events.first,
                folder: events.folder,
                branch: events.branch,
                model: events.model,
                state: if events.open {
                    State::Working
                } else {
                    State::Idle
                },
                tool: events.tool,
                words: events.words,
                at: written,
                since: events.since,
                tokens: Some(events.tokens),
                ..Session::default()
            };
            Some(session.quiet_after(now, BUSY))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use crate::server::now_ms;

    #[test]
    fn events_tell_the_turn() {
        let folder = Folder::new("copilot");
        folder.write(
            r".copilot\session-state\u1\events.jsonl",
            &([
                r#"{"type":"session.start","data":{"context":{"cwd":"/w/bot","branch":"dev"},"selectedModel":"gpt-x"}}"#,
                r#"{"type":"user.message","data":{"content":"hello"}}"#,
                r#"{"type":"tool.execution_start","data":{"toolName":"view"}}"#,
            ]
            .join("\n")
                + "\n"),
        );
        let found = read(&mut Cache::default(), &Home::made_up(&folder.0), now_ms());
        assert_eq!(
            (found[0].id.as_str(), found[0].state),
            ("u1", State::Working)
        );
        assert_eq!(found[0].folder.as_deref(), Some("/w/bot"));
        assert_eq!(found[0].tool.as_deref(), Some("view"));
    }
}
