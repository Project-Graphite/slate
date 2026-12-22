use super::files::{self, Cache, millis, parsed};
use super::home::Home;
use super::{Session, State, WINDOW, text};
use std::path::PathBuf;

const STALE: u64 = 30 * 60_000;

#[derive(Clone, Default)]
struct Chat {
    id: Option<String>,
    folder: Option<String>,
    title: Option<String>,
    model: Option<String>,
    words: Option<String>,
    tool: Option<String>,
    open: bool,
    since: Option<u64>,
    tokens: u64,
}

fn line(chat: &mut Chat, line: &str) {
    let Some(record) = parsed(line) else { return };
    match record["type"].as_str() {
        Some("session") => {
            chat.id = text(&record["id"]);
            chat.folder = text(&record["cwd"]);
        }
        Some("model_change") => chat.model = text(&record["modelId"]),
        Some("session_info") => chat.title = text(&record["name"]).or_else(|| chat.title.take()),
        Some("message") => {
            let message = &record["message"];
            match message["role"].as_str() {
                Some("user") => {
                    chat.open = true;
                    chat.since = millis(&record["timestamp"]);
                }
                Some("toolResult") => chat.open = true,
                Some("assistant") => {
                    chat.model = text(&message["model"]).or_else(|| chat.model.take());
                    chat.tokens += ["input", "output", "cacheRead", "cacheWrite"]
                        .iter()
                        .filter_map(|key| message["usage"][key].as_u64())
                        .sum::<u64>();
                    chat.open = !matches!(
                        message["stopReason"].as_str(),
                        Some("stop" | "length" | "aborted" | "error")
                    );
                    chat.tool = None;
                    for block in message["content"].as_array().into_iter().flatten() {
                        match block["type"].as_str() {
                            Some("toolCall") => chat.tool = text(&block["name"]),
                            Some("text") => chat.words = text(&block["text"]),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn read_from(cache: &mut Cache, provider: &'static str, agent: PathBuf, now: u64) -> Vec<Session> {
    let sessions = agent.join("sessions");
    let logs = cache.listed(&sessions, now, WINDOW, || files::under(&sessions, 2));
    logs.iter()
        .filter_map(|log| {
            let written = files::fresh(log, now, WINDOW)?.at;
            let chat = cache.follow(log, line)?;
            let session = Session {
                provider,
                id: chat.id?,
                title: chat.title,
                folder: chat.folder,
                model: chat.model,
                state: if chat.open {
                    State::Working
                } else {
                    State::Idle
                },
                tool: chat.tool,
                words: chat.words,
                at: written,
                since: chat.since,
                tokens: Some(chat.tokens),
                ..Session::default()
            };
            Some(session.quiet_after(now, STALE))
        })
        .collect()
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    read_from(
        cache,
        "pi",
        home.or("PI_CODING_AGENT_DIR", r".pi\agent"),
        now,
    )
}

pub fn read_gentle(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    read_from(cache, "gentle", home.path.join(r".gentle-shell\agent"), now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use crate::server::now_ms;

    #[test]
    fn a_final_answer_closes_the_turn() {
        let folder = Folder::new("pi");
        let lines = [
            r#"{"type":"session","id":"p1","cwd":"/w/cli"}"#,
            r#"{"type":"message","message":{"role":"user"}}"#,
            r#"{"type":"message","message":{"role":"assistant","model":"m","stopReason":"toolUse","usage":{"input":2,"output":3},"content":[{"type":"toolCall","name":"bash"}]}}"#,
        ]
        .join("\n")
            + "\n";
        folder.write(r".gentle-shell\agent\sessions\d\s.jsonl", &lines);
        let home = Home::made_up(&folder.0);
        let mut cache = Cache::default();
        let found = read_gentle(&mut cache, &home, now_ms());
        assert_eq!(
            (found[0].provider, found[0].state),
            ("gentle", State::Working)
        );
        assert_eq!(found[0].tokens, Some(5));
        folder.write(
            r".gentle-shell\agent\sessions\d\s.jsonl",
            &(lines + "{\"type\":\"message\",\"message\":{\"role\":\"assistant\",\"stopReason\":\"stop\"}}\n"),
        );
        assert_eq!(
            read_gentle(&mut cache, &home, now_ms())[0].state,
            State::Idle
        );
    }
}
