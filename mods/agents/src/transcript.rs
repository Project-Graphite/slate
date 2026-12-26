use crate::sessions::files::millis;
use serde_json::{Value, json};
use std::fs::File;
use std::io::{Read, Result, Seek, SeekFrom};
use std::path::Path;

const SHOWN: usize = 30;
const BLOCK: u64 = 512 * 1024;
const REACH: u64 = 32 * 1024 * 1024;
pub const CHARS: usize = 20_000;
const FOLLOW_UP: &str = "The user sent this follow-up from Beacon: ";

pub fn recent(path: Option<&str>, last: &Value) -> Vec<Value> {
    let mut messages = path
        .and_then(|path| said(Path::new(path)).ok())
        .unwrap_or_default();
    if messages.is_empty()
        && let Some(last) = last.as_str()
    {
        messages.push(json!({"mine": false, "text": last}));
    }
    messages
}

pub fn rows(messages: &Value, agent: &str) -> Vec<Value> {
    let mut mine = None;
    let mut rows = Vec::new();
    for message in messages.as_array().into_iter().flatten() {
        let said = message["mine"] == true;
        if mine.replace(said) != Some(said) {
            rows.push(json!({"text": if said { "You" } else { agent }, "as": "quiet"}));
        }
        rows.push(json!({"text": message["text"], "as": if said { "plain" } else { "markdown" }}));
    }
    rows
}

fn said(path: &Path) -> Result<Vec<Value>> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let mut start = length;
    let mut cut = Vec::new();
    let mut messages = Vec::new();
    while start > 0 && length - start < REACH && messages.len() < SHOWN {
        let end = start;
        start = end.saturating_sub(BLOCK);
        let mut block = vec![0; (end - start) as usize];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut block)?;
        block.append(&mut cut);
        let whole = if start == 0 {
            0
        } else {
            block
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(block.len(), |at| at + 1)
        };
        messages.splice(0..0, spoken(&String::from_utf8_lossy(&block[whole..])));
        block.truncate(whole);
        cut = block;
    }
    messages.drain(..messages.len().saturating_sub(SHOWN));
    Ok(messages)
}

fn spoken(text: &str) -> Vec<Value> {
    let mut messages = text
        .lines()
        .rev()
        .filter(|line| !line.contains("\"tool_use_id\":"))
        .filter_map(|line| message(&serde_json::from_str(line).ok()?))
        .take(SHOWN)
        .collect::<Vec<_>>();
    messages.reverse();
    messages
}

fn message(line: &Value) -> Option<Value> {
    let message = match line["type"].as_str()? {
        "user" | "assistant"
            if ["isSidechain", "isCompactSummary"]
                .iter()
                .all(|flag| line[flag] != true) =>
        {
            &line["message"]
        }
        "response_item" if line["payload"]["type"] == "message" => &line["payload"],
        _ => return None,
    };
    let mine = match message["role"].as_str()? {
        "user" => true,
        "assistant" => false,
        _ => return None,
    };
    let content = &message["content"];
    let text = match content.as_str() {
        Some(text) => text.to_owned(),
        None => content
            .as_array()?
            .iter()
            .filter(|part| {
                matches!(
                    part["type"].as_str(),
                    Some("text" | "input_text" | "output_text")
                )
            })
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let hooked = mine && (text.starts_with('<') || text.starts_with("Stop hook feedback"));
    let text = match text.split_once(FOLLOW_UP).filter(|_| hooked) {
        Some((_, sent)) => sent.trim().trim_end_matches("</system-reminder>").trim(),
        None if hooked || line["isMeta"] == true || mine && text.starts_with("# AGENTS.md") => {
            return None;
        }
        None => text.trim(),
    };
    if text.is_empty() {
        return None;
    }
    let mut shown = text.chars().take(CHARS).collect::<String>();
    if shown.len() < text.len() {
        shown.push('…');
    }
    Some(json!({"mine": mine, "text": shown, "at": millis(&line["timestamp"])}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_said_is_read_from_either_agent() {
        let lines = [
            json!({"type": "user", "message": {"role": "user", "content": "Fix it"}}),
            json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result"}]}}),
            json!({"type": "user", "message": {"role": "user", "content": "<command-name>x</command-name>"}}),
            json!({"type": "user", "isCompactSummary": true, "message": {"role": "user", "content": "Summary"}}),
            json!({"type": "user", "isMeta": true, "message": {"role": "user", "content": "Tool loaded."}}),
            json!({"type": "user", "isMeta": true, "message": {"role": "user", "content": "Stop hook feedback:\nThe lint failed"}}),
            json!({"type": "assistant", "isSidechain": true, "message": {"role": "assistant", "content": "side"}}),
            json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "thinking"}, {"type": "text", "text": "Done"}]}}),
            json!({"type": "response_item", "payload": {"type": "message", "role": "developer", "content": []}}),
            json!({"type": "response_item", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "From Codex"}]}}),
        ];
        let text = lines.map(|line| line.to_string()).join("\n");
        let said = spoken(&text);
        assert_eq!(
            said.iter()
                .map(|message| &message["text"])
                .collect::<Vec<_>>(),
            ["Fix it", "Done", "From Codex"]
        );
        assert_eq!(recent(None, &json!("Bye"))[0]["text"], "Bye");
    }

    #[test]
    fn what_was_said_before_a_long_output_is_still_found() {
        let path = std::env::temp_dir().join(format!("slate-talk-{}.jsonl", std::process::id()));
        let lines = [
            json!({"type": "user", "message": {"role": "user", "content": "Fix it"}}),
            json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "a", "content": "é".repeat(1024 * 1024)}]}}),
            json!({"type": "assistant", "message": {"role": "assistant", "content": "It is \"tool_use_id\": a"}}),
        ];
        std::fs::write(&path, lines.map(|line| line.to_string()).join("\n")).unwrap();
        let found = said(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            found
                .iter()
                .map(|message| &message["text"])
                .collect::<Vec<_>>(),
            ["Fix it", "It is \"tool_use_id\": a"]
        );
    }

    #[test]
    #[ignore = "reads one real session file named in SLATE_TALK"]
    fn show_a_talk() {
        let path = std::env::var("SLATE_TALK").unwrap();
        let start = std::time::Instant::now();
        let found = said(Path::new(&path)).unwrap();
        println!("{} messages in {:?}", found.len(), start.elapsed());
    }

    #[test]
    fn a_reply_sent_from_a_device_is_part_of_the_talk() {
        let lines = [
            json!({"type": "user", "timestamp": "2026-12-24T03:37:43.053Z", "message": {"role": "user", "content": "<task-notification>\n<summary>Stop hook feedback</summary>\n</task-notification>\n<system-reminder>\nStop hook blocking error from command \"Stop\": The user sent this follow-up from Beacon: yes, go\n</system-reminder>"}}),
            json!({"type": "user", "isMeta": true, "message": {"role": "user", "content": "Stop hook feedback:\nThe user sent this follow-up from Beacon: and\nthen stop"}}),
            json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": "It says: The user sent this follow-up from Beacon: yes"}]}}),
        ];
        let said = spoken(&lines.map(|line| line.to_string()).join("\n"));
        assert_eq!(said[0]["text"], "yes, go");
        assert_eq!(said[0]["at"], 1_798_083_463_053_u64);
        assert_eq!(said[1]["text"], "and\nthen stop");
        assert!(said[0]["mine"] == true && said[1]["mine"] == true && said[1]["at"].is_null());
        assert_eq!(
            said[2]["text"],
            "It says: The user sent this follow-up from Beacon: yes"
        );
    }
}
