use crate::collect::transcript;
use crate::local::App;
use crate::wait::until;
use serde_json::{Map, Value, json};
use std::time::Duration;

const SHOWN: usize = 30;
const STEPS_SHOWN: usize = 40;
const BLOCK_CHARS: usize = 100_000;
const CONTEXT_LINES: usize = 3;
const PATIENCE: Duration = Duration::from_secs(4);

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
                "always": covered(pending).1,
                "folder": pending["cwd"],
                "created": pending["created_ms"],
                "expires": pending["expires_ms"],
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
    let hidden = list(snapshot, "sessions")
        .filter(|session| session["dismissed"] == true && session["state"] != "ended")
        .filter(|session| !waiting(session))
        .take(SHOWN)
        .map(row)
        .collect::<Vec<_>>();
    json!({
        "running": true,
        "sessions": sessions.into_iter().take(SHOWN).map(row).collect::<Vec<_>>(),
        "hidden": hidden,
        "requests": requests,
        "snoozedUntil": snapshot["snoozed_until_ms"],
        "stallMinutes": snapshot["config"]["stall_minutes"],
        "clearMinutes": snapshot["config"]["clear_finished_minutes"],
        "unattended": snapshot["config"]["answer_unattended"],
    })
}

fn row(session: &Value) -> Value {
    json!({
        "id": session["session_id"],
        "title": session["display_title"],
        "provider": session["provider"],
        "account": session["account"],
        "project": session["project"],
        "folder": session["cwd"],
        "branch": session["branch"],
        "model": session["model"],
        "state": session["state"],
        "doing": clip(if session["activity"].is_null() { &session["last_message_preview"] } else { &session["activity"] }, 240),
        "at": session["last_event_ms"],
        "since": session["turn_started_ms"],
        "done": session["tasks_completed"],
        "tasks": session["tasks_created"],
        "current": session["task_current"],
        "context": session["usage"]["context_tokens"],
        "queued": list(session, "prompts").filter(|prompt| prompt["status"] == "queued").count(),
        "prompt": refusal(session).is_none(),
        "snoozedUntil": session["snoozed_until_ms"],
    })
}

fn refusal(session: &Value) -> Option<&'static str> {
    let running = matches!(
        session["state"].as_str(),
        Some(
            "starting"
                | "working"
                | "stalled"
                | "needs_permission"
                | "needs_answer"
                | "needs_plan_approval"
                | "needs_mcp_input"
        )
    );
    if session["provider"] != "claude" {
        Some("Only Claude sessions take a prompt from here. Open it in Lattice to type")
    } else if session["state"] == "ended" {
        Some("This session has ended. Continue it in Lattice")
    } else if !running && session["can_wake"] != true {
        Some("Claude is not waiting for a prompt. Open it in Lattice to type")
    } else {
        None
    }
}

pub fn covered(pending: &Value) -> (Vec<Value>, Option<String>) {
    let (permissions, words): (Vec<_>, Vec<_>) = list(pending, "permission_suggestions")
        .filter_map(|suggestion| Some((suggestion.clone(), in_words(suggestion)?)))
        .unzip();
    let words = (!words.is_empty()).then(|| words.join("; "));
    (permissions, words)
}

fn in_words(suggestion: &Value) -> Option<String> {
    let what = match suggestion["type"].as_str()? {
        "addRules" if suggestion["behavior"] == "allow" => list(suggestion, "rules")
            .map(|rule| {
                let tool = rule["toolName"].as_str()?;
                Some(match rule["ruleContent"].as_str() {
                    Some(content) => format!("{tool} matching {content}"),
                    None => format!("every use of {tool}"),
                })
            })
            .collect::<Option<Vec<_>>>()?
            .join(" and "),
        "setMode" => match suggestion["mode"].as_str()? {
            "acceptEdits" => "every file edit".to_owned(),
            mode => format!("everything the {mode} mode allows"),
        },
        "addDirectories" => format!(
            "work in {}",
            list(suggestion, "directories")
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" and ")
        ),
        _ => return None,
    };
    let reach = match suggestion["destination"].as_str()? {
        "session" => "for the rest of this session",
        "localSettings" => "in this project, for you",
        "projectSettings" => "in this project, for everyone who works on it",
        "userSettings" => "in all your projects",
        _ => return None,
    };
    Some(format!("{what}, {reach}"))
}

fn whole(text: &str) -> String {
    let mut shown = text.chars().take(BLOCK_CHARS).collect::<String>();
    if shown.len() < text.len() {
        shown.push_str("\n\nCut here. The rest is only on the PC.");
    }
    shown
}

fn change(old: &str, new: &str) -> String {
    let old = old.lines().collect::<Vec<_>>();
    let new = new.lines().collect::<Vec<_>>();
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let marked = |mark: &'static str, lines: &[&str]| {
        lines
            .iter()
            .map(|line| format!("{mark} {line}"))
            .collect::<Vec<_>>()
    };
    [
        marked(" ", &old[head.saturating_sub(CONTEXT_LINES)..head]),
        marked("-", &old[head..old.len() - tail]),
        marked("+", &new[head..new.len() - tail]),
        marked(
            " ",
            &old[old.len() - tail..(old.len() - tail + CONTEXT_LINES).min(old.len())],
        ),
    ]
    .concat()
    .join("\n")
}

pub fn blocks(pending: &Value) -> Vec<Value> {
    let input = &pending["tool_input"];
    let block = |title: &str, text: &str, diff: bool| json!({"title": title, "text": whole(text), "diff": diff});
    let text = |key: &str| input[key].as_str();
    let mut blocks = Vec::new();
    match pending["tool_name"].as_str().unwrap_or_default() {
        "ExitPlanMode" => {
            if let Some(plan) = pending["plan"].as_str().or_else(|| text("plan")) {
                blocks.push(block("Plan", plan, false));
            }
        }
        "AskUserQuestion" => {}
        "Bash" | "PowerShell" if text("command").is_some() => {
            blocks.push(block("Command", text("command").unwrap_or_default(), false));
            if let Some(why) = text("description") {
                blocks.push(block("Why", why, false));
            }
        }
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => {
            if let Some(path) = text("file_path").or_else(|| text("notebook_path")) {
                blocks.push(block("File", path, false));
            }
            let edits = std::iter::once(input)
                .filter(|edit| edit["old_string"].is_string())
                .chain(list(input, "edits"));
            for edit in edits {
                let changed = change(
                    edit["old_string"].as_str().unwrap_or_default(),
                    edit["new_string"].as_str().unwrap_or_default(),
                );
                let title = if edit["replace_all"] == true {
                    "Change, every place it appears"
                } else {
                    "Change"
                };
                blocks.push(block(title, &changed, true));
            }
            if let Some(content) = text("content").or_else(|| text("new_source")) {
                blocks.push(block("New content", content, false));
            }
        }
        _ => blocks.push(block("Input", &format!("{input:#}"), false)),
    }
    let shown: &[&str] = match pending["tool_name"].as_str().unwrap_or_default() {
        "Bash" | "PowerShell" if text("command").is_some() => &["command", "description"],
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => &[
            "file_path",
            "notebook_path",
            "old_string",
            "new_string",
            "replace_all",
            "edits",
            "content",
            "new_source",
        ],
        _ => &[],
    };
    if !shown.is_empty()
        && let Some(input) = input.as_object()
    {
        let rest = input
            .iter()
            .filter(|(key, _)| !shown.contains(&key.as_str()))
            .map(|(key, value)| format!("{key}: {value}"))
            .collect::<Vec<_>>();
        if !rest.is_empty() {
            blocks.push(block("Also set", &rest.join("\n"), false));
        }
    }
    if let Some(folder) = pending["cwd"].as_str() {
        blocks.push(block("In", folder, false));
    }
    blocks
}

pub fn questions(pending: &Value) -> Vec<Value> {
    list(&pending["tool_input"], "questions")
        .map(|question| {
            json!({
                "text": question["question"],
                "multi": question["multiSelect"] == true,
                "options": list(question, "options").map(|option| option["label"].clone()).collect::<Vec<_>>(),
                "hints": list(question, "options").map(|option| option["description"].as_str().unwrap_or_default()).collect::<Vec<_>>(),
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

fn snapshot(app: &App) -> Result<Value, String> {
    app.ask(&json!({"op": "snapshot"}))
        .map(|mut reply| reply["snapshot"].take())
}

fn session<'a>(snapshot: &'a Value, id: &str) -> Option<&'a Value> {
    list(snapshot, "sessions").find(|session| session["session_id"] == id)
}

fn pending(snapshot: &Value, message: &Value) -> Result<Value, String> {
    list(snapshot, "pending")
        .find(|pending| {
            pending["id"] == message["id"]
                && (message["session"].is_null() || pending["session_id"] == message["session"])
        })
        .cloned()
        .ok_or_else(|| "Nothing to answer. It was answered already or it expired".to_owned())
}

fn confirmed(app: &App, done: impl Fn(&Value) -> bool) -> Result<Value, String> {
    let mut seen = Err("Beacon did not show the change".to_owned());
    until(PATIENCE, || match snapshot(app) {
        Ok(now) if done(&now) => {
            seen = Ok(now);
            true
        }
        Ok(_) => false,
        Err(error) => {
            seen = Err(error);
            false
        }
    });
    seen
}

fn send(app: &App, request: Value, done: impl Fn(&Value) -> bool) -> Result<(), String> {
    app.ask(&request)?;
    confirmed(app, done).map(|_| ())
}

pub fn act(app: &App, message: &Value) -> Result<Value, String> {
    let action = message["act"].as_str().unwrap_or_default();
    let id = || {
        message["session"]
            .as_str()
            .ok_or_else(|| format!("{action} needs session"))
    };
    let said = match action {
        "agents.decide" => decide(app, message)?,
        "agents.request" => {
            let pending = pending(&snapshot(app)?, message)?;
            return Ok(json!({"blocks": blocks(&pending), "always": covered(&pending).1}));
        }
        "agents.detail" => return detail(app, id()?),
        "agents.prompt" => prompt(app, id()?, message["text"].as_str().unwrap_or_default())?,
        "agents.cancel" => {
            let prompt = message["id"].as_u64().ok_or("a prompt is needed")?;
            send(app, json!({"op": "cancel_prompt", "id": prompt}), |now| {
                !list(now, "sessions")
                    .any(|session| list(session, "prompts").any(|queued| queued["id"] == prompt))
            })?;
            "Prompt cancelled".to_owned()
        }
        "agents.seen" => {
            let id = id()?;
            send(app, json!({"op": "acknowledge", "session_id": id}), |now| {
                session(now, id).is_none_or(|session| session["state"] != "done")
            })?;
            "Marked as seen".to_owned()
        }
        "agents.clear" => {
            send(app, json!({"op": "acknowledge_finished"}), |now| {
                !list(now, "sessions")
                    .any(|session| session["state"] == "done" && session["dismissed"] != true)
            })?;
            "Finished sessions cleared".to_owned()
        }
        "agents.dismiss" | "agents.undismiss" => {
            let id = id()?;
            let hide = action == "agents.dismiss";
            let op = if hide { "dismiss" } else { "undismiss" };
            send(app, json!({"op": op, "session_id": id}), |now| {
                session(now, id).is_none_or(|session| (session["dismissed"] == true) == hide)
            })?;
            if hide {
                "Dismissed"
            } else {
                "Back in the list"
            }
            .to_owned()
        }
        "agents.snooze" => snooze(app, message)?,
        "agents.config" => {
            let (key, value) = [
                ("stallMinutes", "stall_minutes"),
                ("clearMinutes", "clear_finished_minutes"),
                ("unattended", "answer_unattended"),
            ]
            .into_iter()
            .find_map(|(name, key)| {
                Some((
                    key,
                    message.get(name).filter(|value| !value.is_null())?.clone(),
                ))
            })
            .ok_or("a setting is needed")?;
            let request = Map::from_iter([
                ("op".to_owned(), json!("set_config")),
                (key.to_owned(), value.clone()),
            ]);
            send(app, request.into(), |now| now["config"][key] == value)?;
            "Beacon setting saved".to_owned()
        }
        _ => return Err(format!("unknown action {action}")),
    };
    Ok(said.into())
}

fn decide(app: &App, message: &Value) -> Result<String, String> {
    let pending = pending(&snapshot(app)?, message)?;
    let words = message["message"]
        .as_str()
        .map(str::trim)
        .filter(|words| !words.is_empty());
    let (said, decision) = match message["decision"].as_str() {
        Some("allow") => ("Allowed".to_owned(), json!({"type": "allow"})),
        Some("always") => {
            let (permissions, covers) = covered(&pending);
            let covers = covers.ok_or("Claude offered no rule to remember")?;
            (
                format!("Always allowed: {covers}"),
                json!({"type": "allow_always", "permissions": permissions}),
            )
        }
        Some("deny") => (
            "Denied".to_owned(),
            json!({"type": "deny", "message": words}),
        ),
        Some("stop") => (
            "Denied and stopped".to_owned(),
            json!({"type": "deny_and_stop", "message": words}),
        ),
        Some("answer") if message["answers"].is_object() => (
            "Answer sent".to_owned(),
            json!({"type": "answer", "answers": message["answers"]}),
        ),
        _ => return Err("unknown decision".to_owned()),
    };
    let id = &pending["id"];
    app.ask(&json!({"op": "decide", "id": id, "decision": decision}))?;
    let now = confirmed(app, |now| {
        !list(now, "pending").any(|left| left["id"] == *id)
    })?;
    if list(&now, "resolved")
        .any(|resolved| resolved["id"] == *id && resolved["resolution"] == "expired")
    {
        return Err("The request expired before the answer reached Claude".to_owned());
    }
    Ok(said)
}

fn prompt(app: &App, id: &str, text: &str) -> Result<String, String> {
    let reply = app.ask(&json!({"op": "queue_prompt", "session_id": id, "text": text}))?;
    let now = snapshot(app)?;
    let latest = session(&now, id)
        .and_then(|session| list(session, "prompts").max_by_key(|prompt| prompt["id"].as_u64()))
        .ok_or("Beacon did not keep the prompt")?;
    if latest["status"] == "failed" {
        return Err(latest["reason"]
            .as_str()
            .unwrap_or("The prompt was not delivered")
            .to_owned());
    }
    Ok(if reply["prompt_path"] == "wake" {
        "Prompt sent".to_owned()
    } else {
        "Prompt queued. It goes in when this turn ends".to_owned()
    })
}

fn snooze(app: &App, message: &Value) -> Result<String, String> {
    let id = message["session"].as_str();
    let minutes = message["minutes"].as_u64().ok_or("a time is needed")?;
    let request = if minutes == 0 {
        json!({"op": "unsnooze", "session_id": id})
    } else {
        json!({"op": "snooze", "session_id": id, "minutes": minutes})
    };
    send(app, request, |now| {
        let until = match id {
            Some(id) => {
                session(now, id).map_or(&Value::Null, |session| &session["snoozed_until_ms"])
            }
            None => &now["snoozed_until_ms"],
        };
        until.is_null() == (minutes == 0)
    })?;
    let what = if id.is_some() {
        "This session"
    } else {
        "Everything"
    };
    Ok(if minutes == 0 {
        format!("{what} is no longer snoozed")
    } else {
        format!("{what} is snoozed for {minutes} minutes")
    })
}

fn detail(app: &App, id: &str) -> Result<Value, String> {
    let now = snapshot(app)?;
    let session = session(&now, id).ok_or("Beacon no longer has that session")?;
    let detail = app.ask(&json!({"op": "detail", "session_id": id}))?["detail"].take();
    let steps = list(&detail, "steps").collect::<Vec<_>>();
    Ok(json!({
        "mode": session["permission_mode"],
        "cannot": refusal(session),
        "usage": session["usage"],
        "tasks": detail["tasks"],
        "steps": steps[steps.len().saturating_sub(STEPS_SHOWN)..]
            .iter()
            .map(|step| json!({"kind": step["kind"], "label": step["label"], "status": step["status"], "at": step["t_ms"]}))
            .collect::<Vec<_>>(),
        "messages": transcript::recent(session["transcript_path"].as_str(), &detail["last_message"]),
        "prompts": list(session, "prompts")
            .map(|prompt| json!({"id": prompt["id"], "text": prompt["preview"], "status": prompt["status"], "reason": prompt["reason"]}))
            .collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::{BEACON, fake};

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

    #[test]
    fn a_suggested_rule_is_said_in_words() {
        let (permissions, words) = covered(&json!({"permission_suggestions": [
            {"type": "addRules", "behavior": "allow", "destination": "localSettings", "rules": [{"toolName": "Bash", "ruleContent": "npm test *"}]},
            {"type": "setMode", "mode": "acceptEdits", "destination": "session"},
            {"type": "addRules", "behavior": "deny", "destination": "session", "rules": [{"toolName": "Read"}]}
        ]}));
        assert_eq!(permissions.len(), 2);
        assert_eq!(
            words.unwrap(),
            "Bash matching npm test *, in this project, for you; every file edit, for the rest of this session"
        );
        assert_eq!(covered(&json!({"permission_suggestions": null})).1, None);
    }

    #[test]
    fn an_edit_reads_as_the_lines_that_change() {
        assert_eq!(
            change("a\nb\nold\nc", "a\nb\nnew\nmore\nc"),
            "  a\n  b\n- old\n+ new\n+ more\n  c"
        );
        let shown = blocks(
            &json!({"tool_name": "Bash", "cwd": "C:\\work", "tool_input": {"command": "git push", "description": "Publish"}}),
        );
        assert_eq!(shown[0]["text"], "git push");
        assert_eq!(shown[2]["title"], "In");
        let unboxed = blocks(
            &json!({"tool_name": "Bash", "tool_input": {"command": "x", "dangerouslyDisableSandbox": true}}),
        );
        assert_eq!(unboxed[1]["text"], "dangerouslyDisableSandbox: true");
    }

    #[test]
    fn writes_reach_beacon_and_are_read_back() {
        let mut state = json!({"snoozed_until_ms": null, "resolved": [], "pending": [
            {"id": 3, "session_id": "s", "kind": "tool", "tool_name": "Bash", "permission_suggestions": [
                {"type": "addRules", "behavior": "allow", "destination": "session", "rules": [{"toolName": "Bash"}]}
            ]}
        ], "sessions": [{"session_id": "s", "provider": "claude", "state": "working", "prompts": []}]});
        let requests = fake::serve(&fake::BEACON, move |request| {
            match request["op"].as_str().unwrap() {
                "decide" => state["pending"] = json!([]),
                "snooze" => state["snoozed_until_ms"] = json!(9),
                "queue_prompt" => {
                    state["sessions"][0]["prompts"] = json!([{"id": 1, "status": "queued"}]);
                    return json!({"ok": true, "prompt_path": "at_turn_end"});
                }
                "cancel_prompt" => return json!({"ok": false, "error": "no prompt 8"}),
                _ => {}
            }
            json!({"ok": true, "snapshot": state})
        });
        let run = |message: Value| act(&fake::BEACON, &message);
        assert!(run(json!({"act": "agents.decide", "decision": "allow"})).is_err());
        assert!(
            run(json!({"act": "agents.decide", "id": 3, "session": "other", "decision": "allow"}))
                .is_err()
        );
        assert_eq!(
            run(json!({"act": "agents.decide", "id": 3, "session": "s", "decision": "always"}))
                .unwrap(),
            "Always allowed: every use of Bash, for the rest of this session"
        );
        assert_eq!(
            run(json!({"act": "agents.snooze", "minutes": 30})).unwrap(),
            "Everything is snoozed for 30 minutes"
        );
        assert_eq!(
            run(json!({"act": "agents.prompt", "session": "s", "text": "go on"})).unwrap(),
            "Prompt queued. It goes in when this turn ends"
        );
        assert_eq!(
            run(json!({"act": "agents.cancel", "id": 8})).unwrap_err(),
            "no prompt 8"
        );
        let sent = requests.try_iter().collect::<Vec<_>>();
        let decided = sent
            .iter()
            .find(|request| request["op"] == "decide")
            .unwrap();
        assert_eq!(decided["id"], 3);
        assert_eq!(decided["decision"]["type"], "allow_always");
        assert_eq!(decided["decision"]["permissions"][0]["type"], "addRules");
        assert!(
            sent.iter()
                .any(|request| request["op"] == "queue_prompt" && request["text"] == "go on")
        );
        fake::clear(&fake::BEACON);
    }

    #[test]
    #[ignore = "reads this PC's Beacon"]
    fn show_the_agents() {
        let state = reduce(&snapshot(&BEACON).unwrap());
        for session in state["sessions"].as_array().unwrap() {
            println!(
                "{} {} prompt={}",
                session["provider"], session["state"], session["prompt"]
            );
        }
        println!("{} requests", state["requests"].as_array().unwrap().len());
        if let Some(id) = state["sessions"][0]["id"].as_str() {
            let detail = detail(&BEACON, id).unwrap();
            println!(
                "{} steps, {} messages",
                detail["steps"].as_array().unwrap().len(),
                detail["messages"].as_array().unwrap().len()
            );
        }
    }
}
