use super::gate::{Card, Decision, Gate};
use super::install;
use super::settings;
use crate::collect::agents;
use serde_json::{Map, Value, json};

const READS: [&str; 5] = ["Read", "Glob", "Grep", "LS", "TodoWrite"];
const DENIED: &str = "Denied from the device.";

fn text<'a>(input: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .find_map(|key| input[*key].as_str())
        .unwrap_or_default()
}

fn object(value: &Value) -> Value {
    match value.as_str() {
        Some(text) => serde_json::from_str::<Value>(text)
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({"input": text})),
        None => value.clone(),
    }
}

pub fn request(agent: &str, input: &Value) -> Option<Card> {
    let session = text(input, &["session_id", "sessionId", "conversation_id"]);
    let folder = match text(input, &["cwd"]) {
        "" => input["workspace_roots"][0].as_str().unwrap_or_default(),
        folder => folder,
    };
    let mut card = match agent {
        "claude" | "codex" | "workbuddy" => Card::new(
            match agent {
                "claude" => "claude",
                "codex" => "codex",
                _ => "workbuddy",
            },
            session,
            input["tool_name"].as_str()?,
            input["tool_input"].clone(),
        ),
        "cursor" => match input["hook_event_name"].as_str()? {
            "beforeShellExecution" => Card::new(
                "cursor",
                session,
                "Bash",
                json!({"command": input["command"].as_str()?}),
            ),
            "beforeMCPExecution" => Card::new(
                "cursor",
                session,
                &format!(
                    "mcp__{}__{}",
                    text(input, &["mcp_server_name", "server"]),
                    text(input, &["tool_name"])
                ),
                object(&input["tool_input"]),
            ),
            _ => return None,
        },
        "copilot" => {
            let mut arguments = object(&input["toolArgs"]);
            if arguments.is_null() {
                arguments = object(&input["tool_args"]);
            }
            let named = text(input, &["toolName", "tool_name"]);
            if named.is_empty() {
                return None;
            }
            let tool = match named.to_lowercase().as_str() {
                "bash" | "powershell" => "Bash",
                "edit" | "str_replace_editor" => "Edit",
                "create" => "Write",
                _ => named,
            };
            if let Some(input) = arguments.as_object_mut() {
                for (from, to) in [
                    ("path", "file_path"),
                    ("old_str", "old_string"),
                    ("new_str", "new_string"),
                    ("file_text", "content"),
                ] {
                    if let Some(value) = input.remove(from) {
                        input.insert(to.to_owned(), value);
                    }
                }
            }
            Card::new("copilot", session, tool, arguments)
        }
        "pi" | "gentle" => Card::new(
            if agent == "pi" { "pi" } else { "gentle" },
            session,
            match input["tool_name"].as_str()? {
                "bash" => "Bash",
                "write" => "Write",
                "edit" => "Edit",
                other => other,
            },
            {
                let mut arguments = input["tool_input"].clone();
                if let Some(input) = arguments.as_object_mut()
                    && let Some(path) = input.remove("path")
                {
                    input.insert("file_path".to_owned(), path);
                }
                arguments
            },
        ),
        _ => return None,
    };
    card.folder = (!folder.is_empty()).then(|| folder.to_owned());
    card.stop = matches!(agent, "claude" | "copilot");
    if agent == "claude" && card.kind == "tool" {
        card.suggestions = input["permission_suggestions"].clone();
        card.always = agents::covered(&json!({"permission_suggestions": card.suggestions})).1;
    }
    Some(card)
}

pub fn response(agent: &str, card: &Card, decision: &Decision) -> Value {
    let allow = matches!(decision.kind.as_str(), "allow" | "always" | "answer");
    let words = decision.message.as_deref().unwrap_or(DENIED);
    let stop = decision.kind == "stop";
    match agent {
        "cursor" if allow => json!({"permission": "allow"}),
        "cursor" => json!({"permission": "deny", "user_message": words, "agent_message": words}),
        "copilot" if allow => json!({"behavior": "allow"}),
        "copilot" => json!({"behavior": "deny", "message": words, "interrupt": stop}),
        "pi" | "gentle" if allow => Value::Null,
        "pi" | "gentle" => json!({"block": true, "reason": words}),
        _ => {
            let mut answer = if allow {
                json!({"behavior": "allow"})
            } else {
                json!({"behavior": "deny", "message": words})
            };
            if stop {
                answer["interrupt"] = true.into();
            }
            if decision.kind == "answer" {
                let mut input = card.input.clone();
                input["answers"] = decision.answers.clone();
                answer["updatedInput"] = input;
            }
            if decision.kind == "always" && agent == "claude" {
                answer["updatedPermissions"] =
                    agents::covered(&json!({"permission_suggestions": card.suggestions}))
                        .0
                        .into();
            }
            json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": answer}})
        }
    }
}

struct Form {
    field: String,
    card: Card,
}

fn elicitation(input: &Value) -> Option<Form> {
    let question = input["message"].as_str()?;
    let fields = input["requested_schema"]["properties"].as_object()?;
    let (field, spec) = fields.iter().next()?;
    if fields.len() != 1
        || spec["type"] != "string"
        || !spec["oneOf"].is_null()
        || !spec["anyOf"].is_null()
    {
        return None;
    }
    let mut card = Card::new(
        "workbuddy",
        text(input, &["session_id"]),
        "Question",
        Value::Null,
    );
    card.kind = "question";
    card.questions = vec![
        json!({"text": question, "options": spec["enum"].as_array().cloned().unwrap_or_default()}),
    ];
    Some(Form {
        field: field.clone(),
        card,
    })
}

fn first(answers: &Value) -> Option<&str> {
    answers.as_object()?.values().next()?.as_str()
}

impl Gate {
    pub fn hook(
        &self,
        agent: &str,
        input: &Value,
        there: &dyn Fn() -> bool,
        reply: &mut dyn FnMut(Option<&Value>) -> bool,
    ) {
        let done = self.answer(agent, input, there, reply);
        if !done {
            reply(None);
        }
    }

    fn answer(
        &self,
        agent: &str,
        input: &Value,
        there: &dyn Fn() -> bool,
        reply: &mut dyn FnMut(Option<&Value>) -> bool,
    ) -> bool {
        let event = text(input, &["hook_event_name"]);
        let session = format!("{agent}:{}", text(input, &["session_id"]));
        if agent == "claude" && matches!(event, "PostToolUse" | "Stop" | "UserPromptSubmit") {
            self.withdraw(|_, card| {
                card["session"] == session
                    && match event {
                        "Stop" => card["kind"] != "reply",
                        "PostToolUse" => card["tool"] == input["tool_name"],
                        _ => true,
                    }
            });
            if event != "Stop" {
                return false;
            }
        }
        let asked = if agent == "ask" { "codex-ask" } else { agent };
        let Some(settings) = self.may_ask(asked) else {
            return false;
        };
        if install::beacon_answers(agent) {
            return false;
        }
        if agent == "claude" && event == "Stop" {
            return self.reply_to_stop(input, &settings, there, reply);
        }
        if agent == "ask" {
            return self.question(input, &settings, there, reply);
        }
        if agent == "workbuddy" && event == "Elicitation" {
            let Some(form) = elicitation(input) else {
                return false;
            };
            let Some((decision, delivered)) = self.wait(form.card, settings.seconds, there) else {
                return false;
            };
            let Some(answer) = first(&decision.answers) else {
                let _ = delivered.send(reply(None));
                return true;
            };
            let _ = delivered.send(reply(Some(&json!({"hookSpecificOutput": {
                "hookEventName": "Elicitation",
                "action": "accept",
                "content": Map::from_iter([(form.field, answer.into())]),
            }}))));
            return true;
        }
        let Some(mut card) = request(agent, input) else {
            return false;
        };
        let folder = card.folder.clone().unwrap_or_default();
        let rememberable = agent == "workbuddy" && READS.contains(&card.tool.as_str());
        if rememberable {
            if settings::Settings::read(&self.folder).is_ok_and(|known| {
                known
                    .remembered
                    .contains(&(folder.clone(), card.tool.clone()))
            }) {
                return reply(Some(&response(
                    agent,
                    &card,
                    &Decision {
                        kind: "allow".to_owned(),
                        message: None,
                        answers: Value::Null,
                    },
                )));
            }
            card.always = Some(format!(
                "{} in this folder, without asking again",
                card.tool
            ));
        }
        let kept = Card {
            input: card.input.clone(),
            suggestions: card.suggestions.clone(),
            ..Card::new(card.provider, "", &card.tool, Value::Null)
        };
        let Some((decision, delivered)) = self.wait(card, settings.seconds, there) else {
            return false;
        };
        let remembered = !(rememberable && decision.kind == "always")
            || self.remember(&folder, &kept.tool).is_ok();
        let out = response(agent, &kept, &decision);
        let sent = reply(Some(&out).filter(|out| !out.is_null()));
        let _ = delivered.send(sent && remembered);
        true
    }

    fn remember(&self, folder: &str, tool: &str) -> std::io::Result<()> {
        let mut known = settings::Settings::read(&self.folder)?;
        known.remembered.push((folder.to_owned(), tool.to_owned()));
        known.write(&self.folder)
    }

    fn reply_to_stop(
        &self,
        input: &Value,
        settings: &settings::Agent,
        there: &dyn Fn() -> bool,
        reply: &mut dyn FnMut(Option<&Value>) -> bool,
    ) -> bool {
        if !settings.reply {
            return false;
        }
        let said = text(input, &["last_assistant_message"])
            .chars()
            .take(3_000)
            .collect::<String>();
        let mut card = Card::new(
            "claude",
            text(input, &["session_id"]),
            "Reply",
            if said.is_empty() {
                Value::Null
            } else {
                json!({"text": said})
            },
        );
        card.kind = "reply";
        card.folder = input["cwd"].as_str().map(str::to_owned);
        let Some((decision, delivered)) = self.wait(card, settings.seconds, there) else {
            return false;
        };
        let out = decision
            .message
            .filter(|_| decision.kind == "answer")
            .map(|message| json!({"decision": "block", "reason": message}));
        let _ = delivered.send(reply(out.as_ref()));
        true
    }

    fn question(
        &self,
        input: &Value,
        settings: &settings::Agent,
        there: &dyn Fn() -> bool,
        reply: &mut dyn FnMut(Option<&Value>) -> bool,
    ) -> bool {
        let Some(question) = input["question"].as_str() else {
            return false;
        };
        let mut card = Card::new("codex", "", "Question", Value::Null);
        card.kind = "question";
        card.questions = vec![json!({
            "text": question,
            "options": input["options"].as_array().cloned().unwrap_or_default(),
        })];
        let Some((decision, delivered)) = self.wait(card, settings.seconds.min(50), there) else {
            return false;
        };
        let _ = delivered.send(reply(first(&decision.answers).map(Value::from).as_ref()));
        true
    }
}
