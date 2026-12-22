use super::files::{self, Cache, millis, parsed};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Default)]
struct Rollout {
    id: Option<String>,
    folder: Option<String>,
    branch: Option<String>,
    model: Option<String>,
    words: Option<String>,
    tool: Option<String>,
    open: Option<bool>,
    since: Option<u64>,
    tokens: Option<u64>,
    at: u64,
    helper: bool,
}

fn line(rollout: &mut Rollout, line: &str) {
    if ![
        r#""session_meta""#,
        r#""event_msg""#,
        r#""turn_context""#,
        r#"function_call""#,
        r#"tool_call""#,
    ]
    .iter()
    .any(|wanted| line.contains(wanted))
    {
        return;
    }
    let Some(record) = parsed(line) else { return };
    let payload = &record["payload"];
    let at = millis(&record["timestamp"]);
    rollout.at = rollout.at.max(at.unwrap_or_default());
    match (record["type"].as_str(), payload["type"].as_str()) {
        (Some("session_meta"), _) => {
            rollout.id = text(&payload["id"]);
            rollout.folder = text(&payload["cwd"]);
            rollout.branch = text(&payload["git"]["branch"]);
            rollout.helper = payload["thread_source"] == "guardian_review"
                || payload["source"]["subagent"].is_string()
                || payload["source"]["subagent"].is_object();
        }
        (Some("turn_context"), _) => rollout.model = text(&payload["model"]),
        (Some("response_item"), Some("function_call" | "custom_tool_call")) => {
            rollout.tool = text(&payload["name"]);
        }
        (Some("event_msg"), Some("task_started")) => {
            rollout.open = Some(true);
            rollout.since = at;
        }
        (Some("event_msg"), Some("task_complete" | "turn_aborted")) => {
            rollout.open = Some(false);
            rollout.tool = None;
        }
        (Some("event_msg"), Some("agent_message")) => rollout.words = text(&payload["message"]),
        (Some("event_msg"), Some("token_count")) => {
            rollout.tokens = payload["info"]["total_token_usage"]["total_tokens"]
                .as_u64()
                .or(rollout.tokens);
        }
        _ => {}
    }
}

#[derive(Clone, Default)]
struct Names(HashMap<String, String>);

fn named(names: &mut Names, line: &str) {
    if let Some(record) = parsed(line)
        && let (Some(id), Some(name)) = (text(&record["id"]), text(&record["thread_name"]))
    {
        names.0.insert(id, name);
    }
}

fn session(cache: &mut Cache, path: &Path, names: &Names, now: u64) -> Option<Session> {
    let written = files::fresh(path, now, WINDOW)?.at;
    let rollout = cache.follow(path, line)?;
    let id = rollout.id.filter(|_| !rollout.helper)?;
    Some(
        Session {
            provider: "codex",
            title: names.0.get(&id).cloned(),
            id,
            folder: rollout.folder,
            branch: rollout.branch,
            model: rollout.model,
            state: if rollout.open.unwrap_or(true) {
                State::Working
            } else {
                State::Idle
            },
            tool: rollout.tool,
            words: rollout.words,
            at: written.max(rollout.at),
            since: rollout.since,
            tokens: rollout.tokens,
            transcript: Some(path.to_owned()),
            ..Session::default()
        }
        .quiet_after(now, BUSY),
    )
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let root = home.or("CODEX_HOME", ".codex");
    let sessions = root.join("sessions");
    let rollouts = cache.listed(&sessions, now, WINDOW, || {
        files::under(&sessions, 4)
            .into_iter()
            .filter(|path| files::name(path).starts_with("rollout-"))
            .collect()
    });
    if rollouts.is_empty() {
        return Vec::new();
    }
    let names = cache
        .follow(&root.join("session_index.jsonl"), named)
        .unwrap_or_default();
    rollouts
        .iter()
        .filter_map(|path| session(cache, path, &names, now))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use crate::server::now_ms;

    #[test]
    fn a_rollout_is_working_until_its_turn_ends() {
        let folder = Folder::new("codex");
        let open = [
            r#"{"type":"session_meta","payload":{"id":"t1","cwd":"C:\\work\\api","git":{"branch":"main"}}}"#,
            r#"{"type":"event_msg","payload":{"type":"task_started"}}"#,
            r#"{"type":"turn_context","payload":{"model":"gpt-x"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"shell"}}"#,
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":900}}}}"#,
        ]
        .join("\n")
            + "\n";
        let file = r".codex\sessions\2026\12\22\rollout-1-t1.jsonl";
        folder.write(file, &open);
        folder.write(
            r".codex\session_index.jsonl",
            "{\"id\":\"t1\",\"thread_name\":\"Tidy\"}\n",
        );
        let home = Home::made_up(&folder.0);
        let mut cache = Cache::default();
        let found = read(&mut cache, &home, now_ms());
        assert_eq!(
            (found[0].id.as_str(), found[0].state),
            ("t1", State::Working)
        );
        assert_eq!(
            (found[0].title.as_deref(), found[0].tokens),
            (Some("Tidy"), Some(900))
        );
        folder.write(
            file,
            &(open + "{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\"}}\n"),
        );
        assert_eq!(read(&mut cache, &home, now_ms())[0].state, State::Idle);
    }
}
