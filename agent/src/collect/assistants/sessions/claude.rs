use super::files::{self, Cache, millis, parsed};
use super::home::Home;
use super::{Session, State, text};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Default)]
struct Chat {
    custom: Option<String>,
    ai: Option<String>,
    model: Option<String>,
    branch: Option<String>,
    words: Option<String>,
    tool: Option<String>,
    message: String,
    counted: u64,
    tokens: u64,
}

fn line(chat: &mut Chat, line: &str) {
    let title = line.contains(r#""custom-title""#) || line.contains(r#""ai-title""#);
    if !title && !line.contains(r#""assistant""#) {
        return;
    }
    let Some(record) = parsed(line) else { return };
    match record["type"].as_str() {
        Some("custom-title") => chat.custom = text(&record["customTitle"]),
        Some("ai-title") => chat.ai = text(&record["aiTitle"]),
        Some("assistant") => said(chat, &record),
        _ => {}
    }
}

fn said(chat: &mut Chat, record: &Value) {
    let message = &record["message"];
    let spent = [
        "input_tokens",
        "output_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ]
    .iter()
    .filter_map(|key| message["usage"][key].as_u64())
    .sum::<u64>();
    let id = message["id"].as_str().unwrap_or_default();
    if id == chat.message {
        chat.tokens -= chat.counted;
    }
    id.clone_into(&mut chat.message);
    chat.counted = spent;
    chat.tokens += spent;
    if record["isSidechain"] == true {
        return;
    }
    chat.model = text(&message["model"])
        .filter(|model| model != "<synthetic>")
        .or_else(|| chat.model.take());
    chat.branch = text(&record["gitBranch"]).or_else(|| chat.branch.take());
    for block in message["content"].as_array().into_iter().flatten() {
        match block["type"].as_str() {
            Some("text") => {
                chat.words = text(&block["text"]);
                chat.tool = None;
            }
            Some("tool_use") => chat.tool = text(&block["name"]),
            _ => {}
        }
    }
}

fn watched(folder: &str) -> bool {
    let folder = folder.replace('\\', "/") + "/";
    !folder.ends_with("/CodexBar/ClaudeProbe/")
        && !folder.contains("/.claude-mem/observer-sessions/")
}

fn status(cache: &mut Cache, home: &Home, root: &Path, status: &Value) -> Option<Session> {
    let pid = status["pid"].as_u64()?;
    let start = status["procStart"]
        .as_str()
        .and_then(|start| start.parse().ok());
    let id = text(&status["sessionId"])?;
    let folder = text(&status["cwd"])?;
    if !watched(&folder) || !home.alive(pid, start) {
        return None;
    }
    let slug = folder
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() {
                letter
            } else {
                '-'
            }
        })
        .collect::<String>();
    let transcript = root.join("projects").join(slug).join(format!("{id}.jsonl"));
    let (mut chat, counted) = cache
        .catch_up::<Chat>(&transcript, line)
        .unwrap_or_default();
    if !counted {
        let newest = cache.newest::<Chat>(&transcript, line).unwrap_or_default();
        chat.custom = newest.custom.or(chat.custom);
        chat.ai = newest.ai.or(chat.ai);
        chat.model = newest.model.or(chat.model);
        chat.branch = newest.branch.or(chat.branch);
        chat.words = newest.words.or(chat.words);
        chat.tool = newest.tool;
    }
    let named = text(&status["name"]).filter(|_| status["nameSource"] != "derived");
    let state = match status["status"].as_str() {
        Some("busy" | "shell") => State::Working,
        Some("waiting") => State::Waiting,
        _ => State::Idle,
    };
    let changed = millis(&status["statusUpdatedAt"]).or_else(|| millis(&status["updatedAt"]));
    Some(Session {
        provider: "claude",
        id,
        title: named.or(chat.custom).or(chat.ai),
        folder: Some(folder),
        branch: chat.branch,
        model: chat.model,
        state,
        waiting: text(&status["waitingFor"]),
        tool: chat.tool,
        words: chat.words,
        at: files::stamp(&transcript)
            .map(|stamp| stamp.at)
            .max(changed)?,
        since: changed,
        tokens: counted.then_some(chat.tokens),
        transcript: Some(transcript),
        ..Session::default()
    })
}

pub fn read(cache: &mut Cache, home: &Home, _now: u64) -> Vec<Session> {
    let mut roots = vec![home.or("CLAUDE_CONFIG_DIR", ".claude")];
    roots.extend(home.claude.iter().cloned());
    roots
        .iter()
        .flat_map(|root| {
            files::entries(&root.join("sessions"))
                .into_iter()
                .filter(|path| path.extension().is_some_and(|kind| kind == "json"))
                .filter_map(|path| status(cache, home, root, &files::json(&path)?))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;

    #[test]
    fn a_running_session_is_read_with_its_transcript() {
        let folder = Folder::new("claude");
        folder.write(
            r".claude\sessions\1.json",
            r#"{"pid":1,"sessionId":"abc","cwd":"/home/me/shop","status":"busy","updatedAt":5000,"name":"shop-1","nameSource":"derived"}"#,
        );
        folder.write(r"proc\1\stat", "");
        let usage = r#"{"type":"assistant","message":{"id":"m1","model":"claude-x","usage":{"input_tokens":10,"output_tokens":5},"content":[{"type":"tool_use","name":"Bash"}]}}"#;
        folder.write(
            r".claude\projects\-home-me-shop\abc.jsonl",
            &format!(
                "{}\n{usage}\n{usage}\n",
                r#"{"type":"ai-title","aiTitle":"Fix the till"}"#
            ),
        );
        let mut home = Home::made_up(&folder.0);
        home.root.clone_from(&folder.0);
        let found = read(&mut Cache::default(), &home, 0);
        assert_eq!(found[0].state, State::Working);
        assert_eq!(found[0].title.as_deref(), Some("Fix the till"));
        assert_eq!(found[0].tool.as_deref(), Some("Bash"));
        assert_eq!(found[0].tokens, Some(15));
        assert!(!watched(r"C:\x\CodexBar\ClaudeProbe"));
    }

    #[test]
    fn a_long_transcript_shows_its_end_before_it_is_counted() {
        let folder = Folder::new("claude-long");
        folder.write(
            r".claude\sessions\1.json",
            r#"{"pid":1,"sessionId":"abc","cwd":"/home/me/shop","status":"busy","updatedAt":5000}"#,
        );
        folder.write(r"proc\1\stat", "");
        let used = |id: &str, tool: &str| {
            format!(
                r#"{{"type":"assistant","message":{{"id":"{id}","usage":{{"input_tokens":10}},"content":[{{"type":"tool_use","name":"{tool}"}}]}}}}"#
            )
        };
        folder.write(
            r".claude\projects\-home-me-shop\abc.jsonl",
            &format!(
                "{}\n{}{}\n",
                used("m1", "Read"),
                format!("{}\n", "x".repeat(1023)).repeat(2048),
                used("m2", "Bash")
            ),
        );
        let mut home = Home::made_up(&folder.0);
        home.root.clone_from(&folder.0);
        let mut cache = Cache::default();
        cache.spent = files::STEP;
        let found = read(&mut cache, &home, 0);
        assert_eq!(found[0].tool.as_deref(), Some("Bash"));
        assert_eq!(found[0].tokens, None);
        cache.forget_unused();
        assert_eq!(read(&mut cache, &home, 0)[0].tokens, Some(20));
    }
}
