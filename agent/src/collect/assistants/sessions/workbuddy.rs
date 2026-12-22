use super::files::{self, Cache, millis, parsed};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};
use serde_json::Value;

const HEARTBEAT: u64 = 90_000;

#[derive(Clone, Default)]
struct Chat {
    folder: Option<String>,
    title: Option<String>,
    ended: bool,
}

fn line(chat: &mut Chat, line: &str) {
    let Some(record) = parsed(line) else { return };
    chat.folder = text(&record["cwd"]).or_else(|| chat.folder.take());
    match record["type"].as_str() {
        Some("ai-title") => chat.title = text(&record["aiTitle"]),
        Some("acp-terminal-state") => chat.ended = true,
        Some("message") => {
            chat.ended = record["role"] == "assistant" && record["status"] == "incomplete";
        }
        Some("function_call" | "function_call_result") => chat.ended = false,
        _ => {}
    }
}

fn running(home: &Home, status: &Value, now: u64) -> Option<Session> {
    let pid = status["pid"].as_u64()?;
    if status["kind"] == "prewarm" || !home.alive(pid, None) {
        return None;
    }
    let started = millis(&status["startedAt"]);
    let heartbeat = millis(&status["lastHeartbeat"])
        .or_else(|| millis(&status["updatedAt"]))
        .or(started)?;
    let over = matches!(
        status["status"]
            .as_str()
            .or_else(|| status["outcome"].as_str()),
        Some("completed" | "stopped" | "failed")
    );
    Some(Session {
        provider: "workbuddy",
        id: text(&status["sessionId"])?,
        folder: text(&status["cwd"]),
        model: text(&status["model"]),
        state: if !over && now.saturating_sub(heartbeat) < HEARTBEAT {
            State::Working
        } else {
            State::Idle
        },
        at: heartbeat,
        since: started,
        ..Session::default()
    })
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let root = home.path.join(".workbuddy");
    let mut found = files::entries(&root.join("sessions"))
        .iter()
        .filter_map(|path| running(home, &files::json(path)?, now))
        .collect::<Vec<_>>();
    let projects = root.join("projects");
    let logs = cache.listed(&projects, now, WINDOW, || {
        files::under(&projects, 2)
            .into_iter()
            .filter(|path| path.extension().is_some_and(|kind| kind == "jsonl"))
            .collect()
    });
    for log in logs {
        let Some(written) = files::fresh(&log, now, WINDOW).map(|stamp| stamp.at) else {
            continue;
        };
        let Some(chat) = cache.follow(&log, line) else {
            continue;
        };
        let id = files::stem(&log);
        if let Some(session) = found.iter_mut().find(|session| session.id == id) {
            session.title = chat.title;
            continue;
        }
        let session = Session {
            provider: "workbuddy",
            id: id.to_owned(),
            title: chat.title,
            folder: chat.folder,
            state: if chat.ended {
                State::Idle
            } else {
                State::Working
            },
            at: written,
            ..Session::default()
        };
        found.push(session.quiet_after(now, BUSY));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use crate::server::now_ms;

    #[test]
    fn a_transcript_without_a_process_is_read_too() {
        let folder = Folder::new("workbuddy");
        folder.write(
            r".workbuddy\projects\p\w1.jsonl",
            "{\"type\":\"message\",\"role\":\"user\",\"cwd\":\"/w/a\"}\n{\"type\":\"ai-title\",\"aiTitle\":\"Plan\"}\n",
        );
        let home = Home::made_up(&folder.0);
        let found = read(&mut Cache::default(), &home, now_ms());
        assert_eq!(
            (found[0].id.as_str(), found[0].state),
            ("w1", State::Working)
        );
        assert_eq!(found[0].title.as_deref(), Some("Plan"));
    }
}
