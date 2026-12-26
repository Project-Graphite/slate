use super::gate::{Decision, Gate};
use super::hooks::{request, response};
use super::install::{Places, Run, added, apply, put, removed, take};
use super::settings::Settings;
use super::{Switch, pipe, tool_server};
use crate::common::until;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn run() -> Run {
    Run {
        exe: "C:/Apps/slate-agents.exe".to_owned(),
        data: "C:/Data Folder".to_owned(),
    }
}

fn temp(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("slate-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn decided(kind: &str) -> Decision {
    Decision {
        kind: kind.to_owned(),
        message: None,
        answers: json!({"Which?": "A"}),
    }
}

#[test]
fn hooks_are_added_beside_what_is_there_and_removed_again_byte_for_byte() {
    let folder = temp("hooks");
    let path = folder.join("settings.json");
    let before = "{\"model\": \"made-up\", \"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"other.exe\"}]}]}, \"a\": 1}\n";
    std::fs::write(&path, before).unwrap();
    put("claude", &path, &run(), 90).unwrap();
    put("claude", &path, &run(), 120).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.find("\"model\"").unwrap() < written.find("\"a\"").unwrap());
    let parsed = serde_json::from_str::<Value>(&written).unwrap();
    assert_eq!(parsed["hooks"]["Stop"].as_array().unwrap().len(), 2);
    assert_eq!(
        parsed["hooks"]["PermissionRequest"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        parsed["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"],
        135
    );
    assert_eq!(
        parsed["hooks"]["PermissionRequest"][0]["hooks"][0]["args"],
        json!(["hook", "claude", "C:/Data Folder"])
    );
    take("claude", &path).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    assert!(!folder.join("settings.json.slate.bak").exists());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_file_only_slate_made_is_deleted_and_later_changes_by_others_are_kept() {
    let folder = temp("hooks-own");
    for agent in [
        "claude",
        "codex",
        "cursor",
        "copilot",
        "pi",
        "gentle",
        "workbuddy",
        "codex-ask",
    ] {
        let path = folder.join(agent);
        put(agent, &path, &run(), 90).unwrap();
        take(agent, &path).unwrap();
        assert!(!path.exists(), "{agent}");
    }
    let installed = added("cursor", "", &run(), 90, false).unwrap();
    let mut later = serde_json::from_str::<Value>(&installed).unwrap();
    later["hooks"]["afterFileEdit"] = json!([{"command": "format"}]);
    let left = removed("cursor", &later.to_string(), None)
        .unwrap()
        .unwrap();
    assert!(left.contains("format") && !left.contains("slate-agents"));
    let toml = "model = \"x\"\n\n[mcp_servers.other]\ncommand = \"o\"\n";
    let foreign = "[mcp_servers.slate]\ncommand = \"roofing\"\n";
    assert!(added("codex-ask", foreign, &run(), 90, false).is_err());
    assert_eq!(
        removed("codex-ask", foreign, None).unwrap().unwrap(),
        foreign
    );
    let with = added("codex-ask", toml, &run(), 90, false).unwrap();
    assert!(with.starts_with(toml) && with.contains("[mcp_servers.slate]"));
    assert_eq!(
        removed("codex-ask", &with, Some(toml)).unwrap().unwrap(),
        toml
    );
    assert!(added("claude", "// mine\n{}", &run(), 90, false).is_err());
    assert!(added("claude", "{\"hooks\": []}", &run(), 90, false).is_err());
    assert!(added("pi", "export default 1", &run(), 90, false).is_err());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn each_agent_is_answered_in_its_own_words() {
    let claude = request("claude", &json!({"session_id": "s", "cwd": "C:\\work", "tool_name": "Bash", "tool_input": {"command": "git push"},
        "permission_suggestions": [{"type": "addRules", "behavior": "allow", "destination": "session", "rules": [{"toolName": "Bash"}]}]})).unwrap();
    assert_eq!(claude.session, "claude:s");
    assert!(claude.always.is_some() && claude.stop);
    let always = response("claude", &claude, &decided("always"));
    assert_eq!(
        always["hookSpecificOutput"]["decision"]["updatedPermissions"][0]["type"],
        "addRules"
    );
    assert_eq!(
        response("claude", &claude, &decided("stop"))["hookSpecificOutput"]["decision"]["interrupt"],
        true
    );
    assert_eq!(
        response("claude", &claude, &decided("answer"))["hookSpecificOutput"]["decision"]["updatedInput"]
            ["answers"]["Which?"],
        "A"
    );
    let cursor = request("cursor", &json!({"hook_event_name": "beforeShellExecution", "conversation_id": "c", "command": "ls", "workspace_roots": ["C:/w"]})).unwrap();
    assert_eq!(
        response("cursor", &cursor, &decided("allow")),
        json!({"permission": "allow"})
    );
    let copilot = request("copilot", &json!({"sessionId": "p", "toolName": "edit", "toolArgs": "{\"path\":\"a.rs\",\"new_str\":\"x\"}"})).unwrap();
    assert_eq!(
        copilot.input,
        json!({"file_path": "a.rs", "new_string": "x"})
    );
    assert_eq!(
        response("copilot", &copilot, &decided("deny"))["behavior"],
        "deny"
    );
    let pi = request(
        "pi",
        &json!({"tool_name": "bash", "tool_input": {"command": "ls"}}),
    )
    .unwrap();
    assert_eq!(response("pi", &pi, &decided("allow")), Value::Null);
    assert!(request("cursor", &json!({"hook_event_name": "stop"})).is_none());
}

fn gate(folder: &Path, watched: bool) -> (Arc<Gate>, Arc<AtomicBool>) {
    let watched = Arc::new(AtomicBool::new(watched));
    let watching = watched.clone();
    let gate = Gate::new(
        folder.to_owned(),
        Places::made_up(folder.join("home")),
        Box::new(move || watching.load(Ordering::Relaxed)),
        Box::new(|_| {}),
    );
    gate.set(true, false);
    (Arc::new(gate), watched)
}

#[test]
fn a_hook_reaches_the_tablet_through_the_pipe_and_hands_back_when_nobody_watches() {
    let folder = temp("pipe");
    let (gate, watched) = gate(&folder, false);
    assert!(pipe::ask(&folder, "workbuddy", &json!({})).is_none());
    let served = gate.clone();
    let at = folder.clone();
    std::thread::spawn(move || {
        pipe::serve(
            &at,
            Arc::new(
                move |agent: &str,
                      input: &Value,
                      caller: &pipe::Caller,
                      reply: &mut dyn FnMut(Option<&Value>) -> bool| {
                    served.hook(agent, input, &|| caller.there(), reply);
                },
            ),
        )
    });
    assert!(until(Duration::from_secs(2), || folder
        .join("hooks-endpoint")
        .exists()));
    let input = json!({"session_id": "s", "cwd": "C:\\w", "tool_name": "Read", "tool_input": {"file_path": "a"}});
    assert!(pipe::ask(&folder, "workbuddy", &input).is_none());
    watched.store(true, Ordering::Relaxed);
    let asking = |folder: PathBuf, input: Value| {
        std::thread::spawn(move || pipe::ask(&folder, "workbuddy", &input))
    };
    let waiting = asking(folder.clone(), input.clone());
    assert!(until(Duration::from_secs(3), || gate.state()["requests"]
        [0]["id"]
        .is_u64()));
    let id = gate.state()["requests"][0]["id"].clone();
    let decide = |id: &Value, decision: &str| {
        gate.act(&json!({"act": "approvals.decide", "id": id, "decision": decision}))
    };
    assert!(decide(&id, "stop").is_err());
    assert_eq!(
        decide(&id, "always").unwrap(),
        "Always allowed: Read in this folder, without asking again"
    );
    assert_eq!(
        waiting.join().unwrap().unwrap()["hookSpecificOutput"]["decision"]["behavior"],
        "allow"
    );
    assert!(decide(&id, "allow").is_err());
    assert_eq!(
        pipe::ask(&folder, "workbuddy", &input).unwrap()["hookSpecificOutput"]["decision"]["behavior"],
        "allow"
    );
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn only_the_call_that_ran_takes_its_card_with_it() {
    let folder = temp("passed");
    let (gate, _) = gate(&folder, true);
    let asked = |command: &str, agent: Value| {
        let input = json!({"session_id": "s", "tool_name": "Bash", "tool_input": {"command": command}, "agent_id": agent});
        let card = request("claude", &input).unwrap();
        gate.offer(String::new(), card, 60, Box::new(|_| Ok(())));
    };
    asked("git push", Value::Null);
    asked("ls", Value::Null);
    asked("ls", json!("helper"));
    let heard = |mut input: Value| {
        input["session_id"] = "s".into();
        gate.hook("claude", &input, &|| true, &mut |_| true);
        gate.state()["requests"].as_array().unwrap().len()
    };
    let ran = json!({"hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_input": {"command": "ls"}});
    assert_eq!(heard(ran), 2);
    assert_eq!(heard(json!({"hook_event_name": "Stop"})), 1);
    assert_eq!(
        heard(json!({"hook_event_name": "Stop", "agent_id": "helper"})),
        0
    );
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_answer_that_did_not_arrive_is_offered_again() {
    let folder = temp("failed");
    let (gate, _) = gate(&folder, true);
    let card = request("claude", &json!({"tool_name": "Bash"})).unwrap();
    let id = gate.offer(
        "vibe:1:a".to_owned(),
        card,
        60,
        Box::new(|_| Err("gone".to_owned())),
    );
    assert!(
        gate.act(&json!({"act": "approvals.decide", "id": id, "decision": "allow"}))
            .is_err()
    );
    assert_eq!(gate.take_failed(), ["vibe:1:a"]);
    assert!(gate.take_failed().is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_question_tool_speaks_the_tool_server_protocol() {
    let ask = |input: &Value| Some(input["options"][1].clone());
    let call = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "ask_on_tablet", "arguments": {"question": "Which?", "options": ["a", "b"]}}});
    assert_eq!(
        tool_server(&call, ask).unwrap()["result"]["content"][0]["text"],
        "b"
    );
    assert!(
        tool_server(
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            ask
        )
        .is_none()
    );
    assert_eq!(
        tool_server(&json!({"id": 1, "method": "tools/list"}), ask).unwrap()["result"]["tools"][0]
            ["name"],
        "ask_on_tablet"
    );
}

#[test]
fn hooks_get_no_answer_while_approvals_are_off() {
    let folder = temp("approvals-off");
    let switch = Arc::new(Switch::default());
    switch.set(true);
    let answer: Arc<pipe::Answer> = Arc::new(
        |_: &str, _: &Value, _: &pipe::Caller, reply: &mut dyn FnMut(Option<&Value>) -> bool| {
            reply(Some(&json!("yes")));
        },
    );
    let (serving, at) = (switch.clone(), folder.clone());
    std::thread::spawn(move || super::serve(&serving, &at, answer));
    let answered = || pipe::ask(&folder, "claude", &json!({})) == Some(json!("yes"));
    assert!(until(Duration::from_secs(5), answered));
    switch.set(false);
    super::close(&folder);
    assert!(!folder.join("hooks-endpoint").exists());
    assert_eq!(pipe::ask(&folder, "claude", &json!({})), None);
    switch.set(true);
    assert!(until(Duration::from_secs(5), answered));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn what_a_stopped_slate_left_behind_closes_without_an_error() {
    let folder = temp("approvals-left");
    let endpoint = folder.join("hooks-endpoint");
    std::fs::write(&endpoint, "\\\\.\\pipe\\slate-hooks-gone\ntoken\n").unwrap();
    pipe::close(&folder).unwrap();
    assert!(!endpoint.exists());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn switching_off_takes_slates_hooks_out_of_every_recorded_file_and_leaves_the_rest() {
    let folder = temp("disconnect");
    let places = Places::made_up(folder.join("home"));
    let path = folder.join(r"home\.claude\settings.json");
    let before = "{\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"other.exe\"}]}]}}\n";
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, before).unwrap();
    let exe = Path::new(r"C:\Apps\slate-agents.exe");
    assert!(apply(&folder, &places, exe, true).is_empty());
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains("C:/Apps/slate-agents.exe"));
    assert_eq!(
        Settings::read(&folder).unwrap().files["claude"],
        [path.display().to_string()]
    );
    assert!(apply(&folder, &places, exe, false).is_empty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    assert!(Settings::read(&folder).unwrap().files.is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn hooks_of_an_older_slate_are_replaced_when_on_and_removed_when_off() {
    let folder = temp("older");
    let places = Places::made_up(folder.join("home"));
    let path = folder.join(r"home\.claude\settings.json");
    let older = json!({"model": "m", "hooks": {"PermissionRequest": [{"matcher": "*", "hooks": [
        {"type": "command", "command": "C:/Apps/Slate.exe", "args": ["hook", "claude"]}
    ]}]}})
    .to_string();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let exe = Path::new(r"C:\Apps\slate-agents.exe");
    for on in [true, false] {
        std::fs::write(&path, &older).unwrap();
        assert!(apply(&folder, &places, exe, on).is_empty());
        let left = std::fs::read_to_string(&path).unwrap();
        assert!(!left.contains("Slate.exe") && left.contains("\"model\""));
        assert_eq!(left.contains("slate-agents.exe"), on);
    }
    assert!(!folder.join(r"home\.codex").exists());
    std::fs::remove_dir_all(folder).unwrap();
}
