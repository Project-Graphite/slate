use super::files::{self, Cache, millis, parsed};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Default)]
struct Steps {
    open: bool,
    model: Option<String>,
    tool: Option<String>,
    words: Option<String>,
    since: Option<u64>,
    at: u64,
    tokens: u64,
}

fn line(steps: &mut Steps, line: &str) {
    let Some(record) = parsed(line) else { return };
    let at = millis(&record["created_at"]);
    steps.at = steps.at.max(at.unwrap_or_default());
    match record["type"].as_str() {
        Some("USER_INPUT") => {
            steps.open = true;
            steps.since = at;
        }
        Some("PLANNER_RESPONSE") => {
            steps.model = text(&record["model"]).or_else(|| steps.model.take());
            steps.words = text(&record["content"]).or_else(|| steps.words.take());
            steps.tokens += ["input_tokens", "output_tokens", "cache_read_tokens"]
                .iter()
                .filter_map(|key| record[key].as_u64())
                .sum::<u64>();
            let calls = record["tool_calls"].as_array();
            steps.tool = calls
                .and_then(|calls| calls.last())
                .and_then(|call| text(&call["name"]));
            steps.open = record["status"] != "ERROR"
                && (record["status"] == "RUNNING" || steps.tool.is_some());
        }
        Some("ERROR_MESSAGE") => steps.open = false,
        _ => {}
    }
}

fn annotation(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix(':'))
        .map(|value| value.trim().trim_matches(['"', '\'']).replace("\\\"", "\""))
        .filter(|value| !value.is_empty())
}

#[derive(Clone, Default)]
struct Folders(HashMap<String, String>);

fn folder_of(folders: &mut Folders, line: &str) {
    if let Some(record) = parsed(line)
        && let (Some(id), Some(folder)) =
            (text(&record["conversationId"]), text(&record["workspace"]))
    {
        folders.0.insert(id, folder);
    }
}

fn session(cache: &mut Cache, root: &Path, id: &str, now: u64) -> Option<Session> {
    let transcript = root
        .join("brain")
        .join(id)
        .join(r".system_generated\logs\transcript.jsonl");
    let written = files::fresh(&transcript, now, WINDOW)?.at;
    let note = std::fs::read_to_string(root.join("annotations").join(format!("{id}.pbtxt")))
        .unwrap_or_default();
    if annotation(&note, "archived").as_deref() == Some("true") {
        return None;
    }
    let first = files::first_line(&transcript)?;
    if first["type"] != "USER_INPUT" && first["source"] != "USER_EXPLICIT" {
        return None;
    }
    let steps = cache.follow(&transcript, line)?;
    let folders = cache
        .follow(&root.join("history.jsonl"), folder_of)
        .unwrap_or_default();
    Some(
        Session {
            provider: "antigravity",
            id: id.to_owned(),
            title: annotation(&note, "title"),
            folder: folders.0.get(id).cloned(),
            model: steps.model,
            state: if steps.open {
                State::Working
            } else {
                State::Idle
            },
            tool: steps.tool,
            words: steps.words,
            at: written.max(steps.at),
            since: steps.since,
            tokens: Some(steps.tokens),
            ..Session::default()
        }
        .quiet_after(now, BUSY),
    )
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    ["antigravity", "antigravity-cli"]
        .into_iter()
        .flat_map(|name| {
            let root = home.path.join(".gemini").join(name);
            let brain = root.join("brain");
            let logs = cache.listed(&brain, now, WINDOW, || {
                files::entries(&brain)
                    .iter()
                    .map(|folder| folder.join(r".system_generated\logs\transcript.jsonl"))
                    .collect()
            });
            logs.iter()
                .filter_map(|log| log.ancestors().nth(3))
                .filter_map(|folder| session(cache, &root, files::name(folder), now))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use crate::server::now_ms;

    #[test]
    fn a_conversation_is_read_and_an_archived_one_is_left_out() {
        let folder = Folder::new("antigravity");
        let lines = [
            r#"{"type":"USER_INPUT","created_at":"2026-01-01T00:00:00Z"}"#,
            r#"{"type":"PLANNER_RESPONSE","model":"gemini-x","input_tokens":4,"output_tokens":2,"tool_calls":[{"name":"run_command"}]}"#,
        ]
        .join("\n")
            + "\n";
        folder.write(
            r".gemini\antigravity-cli\brain\c1\.system_generated\logs\transcript.jsonl",
            &lines,
        );
        folder.write(
            r".gemini\antigravity-cli\history.jsonl",
            "{\"conversationId\":\"c1\",\"workspace\":\"C:\\\\work\\\\maps\"}\n",
        );
        let home = Home::made_up(&folder.0);
        let found = read(&mut Cache::default(), &home, now_ms());
        assert_eq!((found[0].state, found[0].tokens), (State::Working, Some(6)));
        assert_eq!(found[0].folder.as_deref(), Some(r"C:\work\maps"));
        folder.write(
            r".gemini\antigravity-cli\annotations\c1.pbtxt",
            "title:\"Old\"\narchived:true\n",
        );
        assert!(read(&mut Cache::default(), &home, now_ms()).is_empty());
    }
}
