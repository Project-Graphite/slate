use crate::local::BEACON;
use serde_json::{Value, json};

const SHOWN: usize = 30;

fn list<'a>(from: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    from[key].as_array().into_iter().flatten()
}

pub fn reduce(snapshot: &Value) -> Value {
    let requests = list(snapshot, "pending")
        .map(|pending| {
            json!({
                "id": pending["id"],
                "session": pending["session_id"],
                "kind": pending["kind"],
                "tool": pending["tool_name"],
                "preview": clip(&pending["preview"], 1_200),
                "plan": clip(&pending["plan"], 12_000),
                "questions": if pending["kind"] == "question" { questions(pending) } else { Vec::new() },
            })
        })
        .collect::<Vec<_>>();
    let waiting = |session: &Value| {
        requests
            .iter()
            .any(|request| request["session"] == session["session_id"])
    };
    let mut sessions = list(snapshot, "sessions")
        .filter(|session| {
            session["state"] != "ended" && session["dismissed"] != true || waiting(session)
        })
        .collect::<Vec<_>>();
    sessions.sort_by_key(|session| {
        (
            !waiting(session),
            std::cmp::Reverse(session["last_event_ms"].as_u64()),
        )
    });
    json!({
        "running": true,
        "sessions": sessions.iter().take(SHOWN).map(|session| json!({
            "id": session["session_id"],
            "title": session["display_title"],
            "provider": session["provider"],
            "project": session["project"],
            "state": session["state"],
            "doing": clip(if session["activity"].is_null() { &session["last_message_preview"] } else { &session["activity"] }, 240),
            "at": session["last_event_ms"],
            "done": session["tasks_completed"],
            "tasks": session["tasks_created"],
        })).collect::<Vec<_>>(),
        "requests": requests,
    })
}

fn questions(pending: &Value) -> Vec<Value> {
    list(&pending["tool_input"], "questions")
        .map(|question| {
            json!({
                "text": question["question"],
                "multi": question["multiSelect"] == true,
                "options": list(question, "options").map(|option| option["label"].clone()).collect::<Vec<_>>(),
            })
        })
        .collect()
}

fn clip(text: &Value, limit: usize) -> Option<String> {
    let text = text.as_str()?;
    let mut clipped = text.chars().take(limit).collect::<String>();
    if clipped.len() < text.len() {
        clipped.push('…');
    }
    Some(clipped)
}

pub fn decide(message: &Value) -> Result<&'static str, String> {
    let id = message["id"].as_u64().ok_or("a request is needed")?;
    let (said, decision) = match message["decision"].as_str() {
        Some("allow") => ("Allowed", json!({"type": "allow"})),
        Some("deny") => ("Denied", json!({"type": "deny"})),
        Some("answer") if message["answers"].is_object() => (
            "Answer sent",
            json!({"type": "answer", "answers": message["answers"]}),
        ),
        _ => return Err("unknown decision".to_owned()),
    };
    BEACON
        .ask(&json!({"op": "decide", "id": id, "decision": decision}))
        .map(|()| said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_sessions_come_first_and_ended_ones_are_dropped() {
        let reduced = reduce(&json!({
            "pending": [{"id": 7, "session_id": "b", "kind": "tool", "tool_name": "Bash", "preview": "git push"}],
            "sessions": [
                {"session_id": "a", "state": "working", "last_event_ms": 9, "display_title": "A"},
                {"session_id": "b", "state": "needs_permission", "last_event_ms": 1, "display_title": "B"},
                {"session_id": "c", "state": "ended", "last_event_ms": 99, "display_title": "C"}
            ]
        }));
        assert_eq!(reduced["sessions"].as_array().unwrap().len(), 2);
        assert_eq!(reduced["sessions"][0]["id"], "b");
        assert_eq!(reduced["requests"][0]["preview"], "git push");
    }
}
