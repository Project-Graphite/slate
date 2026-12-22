use crate::collect::quotas::tail;
use serde_json::{Value, json};
use std::path::Path;

const SHOWN: usize = 12;
const CHARS: usize = 4_000;

pub fn recent(path: Option<&str>, last: &Value) -> Vec<Value> {
    let mut messages = path
        .and_then(|path| tail(Path::new(path)))
        .map(|text| spoken(&text))
        .unwrap_or_default();
    if messages.is_empty()
        && let Some(last) = last.as_str()
    {
        messages.push(json!({"mine": false, "text": last}));
    }
    messages
}

fn spoken(text: &str) -> Vec<Value> {
    let mut messages = text
        .lines()
        .rev()
        .filter_map(|line| message(&serde_json::from_str(line).ok()?))
        .take(SHOWN)
        .collect::<Vec<_>>();
    messages.reverse();
    messages
}

fn message(line: &Value) -> Option<Value> {
    let message = match line["type"].as_str()? {
        "user" | "assistant"
            if ["isMeta", "isSidechain", "isCompactSummary"]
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
    let text = text.trim();
    if text.is_empty() || mine && (text.starts_with('<') || text.starts_with("# AGENTS.md")) {
        return None;
    }
    let mut shown = text.chars().take(CHARS).collect::<String>();
    if shown.len() < text.len() {
        shown.push('…');
    }
    Some(json!({"mine": mine, "text": shown}))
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
}
