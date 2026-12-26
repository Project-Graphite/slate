use crate::common::span;
use serde_json::{Map, Value, json};

fn list<'a>(from: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    from[key].as_array().into_iter().flatten()
}

pub fn wants(card: &Value) -> String {
    match card["kind"].as_str() {
        Some("question") => "Has a question".to_owned(),
        Some("plan") => "Wants to start its plan".to_owned(),
        Some("reply") => "Finished its turn".to_owned(),
        _ => format!("Wants to use {}", card["tool"].as_str().unwrap_or_default()),
    }
}

fn summary(card: &Value) -> Option<String> {
    let text = card["plan"]
        .as_str()
        .or_else(|| card["preview"].as_str())
        .or_else(|| card["questions"][0]["text"].as_str())?;
    Some(text.chars().take(200).collect())
}

fn asked(card: &Value) -> Value {
    json!({"request": card["id"]})
}

fn decision(card: &Value, decision: &str) -> Value {
    json!({"act": "", "id": card["id"], "session": card["session"], "decision": decision})
}

fn button(title: &str, card: &Value, act: &str, kind: &str) -> Value {
    let mut press = decision(card, kind);
    press["act"] = act.into();
    json!({"title": title, "press": press})
}

fn quick(card: &Value, act: &str) -> Vec<Value> {
    if card["kind"] != "tool" {
        return Vec::new();
    }
    let mut allow = button("Hold to allow", card, act, "allow");
    allow["hold"] = true.into();
    allow["strong"] = true.into();
    vec![button("Deny", card, act, "deny"), allow]
}

pub fn line(card: &Value, act: &str, name: &str) -> Value {
    json!({
        "title": wants(card),
        "sub": summary(card),
        "note": name,
        "icon": "bell",
        "tone": "accent",
        "open": asked(card),
        "buttons": quick(card, act),
    })
}

pub fn notice(module: &str, card: &Value, act: &str, name: &str) -> Value {
    json!({
        "id": card["id"].to_string(),
        "mod": module,
        "title": format!("{name}: {}", wants(card)),
        "text": summary(card),
        "icon": "bell",
        "until": card["expires"],
        "open": asked(card),
        "buttons": quick(card, act),
    })
}

pub fn gone() -> Value {
    json!({"title": "Request", "rows": [{"text": "This request was answered or it expired."}]})
}

pub struct Sheet<'a> {
    pub card: &'a Value,
    pub blocks: &'a [Value],
    pub always: &'a Value,
    pub act: &'a str,
    pub name: &'a str,
    pub deny_with_words: bool,
}

impl Sheet<'_> {
    pub fn view(&self, now: u64) -> Value {
        let (card, act) = (self.card, self.act);
        let kind = card["kind"].as_str().unwrap_or_default();
        let left = card["expires"]
            .as_u64()
            .unwrap_or_default()
            .saturating_sub(now);
        let expiry = if left < 60_000 {
            format!("{} s", left / 1_000)
        } else {
            span(left)
        };
        let mut rows =
            vec![json!({"text": format!("{}. Expires in {expiry}", self.name), "as": "quiet"})];
        for block in self.blocks {
            let title = block["title"].as_str().unwrap_or_default();
            if !matches!(kind, "plan" | "reply") {
                rows.push(json!({"text": title, "as": "quiet"}));
            }
            let shown = if block["diff"] == true {
                "diff"
            } else if matches!(title, "Plan" | "Why") {
                "markdown"
            } else {
                "code"
            };
            rows.push(json!({"text": block["text"], "as": shown}));
        }
        let mut buttons = Vec::new();
        let write = |hint: &str, send: &str, kind: &str| {
            let mut press = decision(card, kind);
            press["act"] = act.into();
            json!({"write": {"hint": hint, "lines": 3, "send": send, "press": press}})
        };
        match kind {
            "reply" => {
                rows.push(write("What should it do next", "Send", "answer"));
                buttons.push(button("Let it finish", card, act, "deny"));
            }
            "question" => {
                let mut texts = Vec::new();
                for question in list(card, "questions") {
                    let text = question["text"].as_str().unwrap_or_default();
                    texts.push(text);
                    rows.push(json!({"text": text, "as": "markdown"}));
                    let from = list(question, "options")
                        .enumerate()
                        .map(|(at, option)| {
                            json!({"id": option, "title": option, "sub": question["hints"][at].as_str().filter(|hint| !hint.is_empty())})
                        })
                        .collect::<Vec<_>>();
                    rows.push(json!({"choose": {
                        "id": text,
                        "many": question["multi"] == true,
                        "from": from,
                        "own": card["provider"] != "vibe",
                    }}));
                }
                if self.deny_with_words {
                    rows.push(write("Or say what to do instead", "Send instead", "deny"));
                }
                let mut send = button("Send the answer", card, act, "answer");
                send["press"]["questions"] = json!(texts);
                send["strong"] = true.into();
                buttons.push(button("Dismiss the question", card, act, "deny"));
                buttons.push(send);
            }
            _ => {
                if let Some(covers) = self.always.as_str() {
                    rows.push(
                        json!({"text": format!("Always allow covers: {covers}"), "as": "quiet"}),
                    );
                }
                let plan = kind == "plan";
                rows.push(write(
                    if plan {
                        "What should change in the plan"
                    } else {
                        "Message for the agent if you deny"
                    },
                    "Deny with this message",
                    "deny",
                ));
                buttons.push(button("Deny", card, act, "deny"));
                if card["stop"] != false {
                    let mut stop = button("Deny and stop", card, act, "stop");
                    stop["hold"] = true.into();
                    stop["danger"] = true.into();
                    buttons.push(stop);
                }
                if self.always.is_string() {
                    let mut always = button("Always allow", card, act, "always");
                    always["hold"] = true.into();
                    buttons.push(always);
                }
                let mut allow = button(
                    if plan {
                        "Hold to approve"
                    } else {
                        "Hold to allow"
                    },
                    card,
                    act,
                    "allow",
                );
                allow["hold"] = true.into();
                allow["strong"] = true.into();
                buttons.push(allow);
            }
        }
        json!({"title": wants(card), "rows": rows, "buttons": buttons, "again": 2000})
    }
}

pub fn pressed(message: &Value) -> Result<Value, String> {
    let mut act = message["with"].clone();
    if let Some(text) = message["text"]
        .as_str()
        .filter(|text| !text.trim().is_empty())
    {
        act["message"] = text.into();
        act["text"] = text.into();
    }
    if act["decision"] == "answer" && act["questions"].is_array() {
        let answers = list(&act, "questions")
            .filter_map(Value::as_str)
            .map(|question| {
                let picked = list(&message["chosen"], question)
                    .filter_map(Value::as_str)
                    .filter(|picked| !picked.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                if picked.is_empty() {
                    Err("Answer every question first".to_owned())
                } else {
                    Ok((question.to_owned(), Value::from(picked)))
                }
            })
            .collect::<Result<Map<_, _>, _>>()?;
        act["answers"] = answers.into();
    }
    Ok(act)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet<'a>(card: &'a Value, blocks: &'a [Value]) -> Sheet<'a> {
        Sheet {
            card,
            blocks,
            always: &card["always"],
            act: "approvals.decide",
            name: "Claude Code, shop",
            deny_with_words: true,
        }
    }

    fn titles(view: &Value) -> Vec<&str> {
        list(view, "buttons")
            .filter_map(|button| button["title"].as_str())
            .collect()
    }

    #[test]
    fn a_tool_request_shows_all_of_it_and_is_held_to_be_allowed() {
        let card = json!({"id": 4, "session": "claude:s", "kind": "tool", "tool": "Edit", "preview": "a.rs", "stop": true, "always": "every file edit", "expires": 90_000});
        let blocks = [json!({"title": "Change", "text": "- a\n+ b", "diff": true})];
        let view = sheet(&card, &blocks).view(40_000);
        assert_eq!(view["title"], "Wants to use Edit");
        assert_eq!(
            view["rows"][0]["text"],
            "Claude Code, shop. Expires in 50 s"
        );
        assert_eq!(view["rows"][2], json!({"text": "- a\n+ b", "as": "diff"}));
        assert_eq!(
            titles(&view),
            ["Deny", "Deny and stop", "Always allow", "Hold to allow"]
        );
        assert_eq!(view["buttons"][3]["hold"], true);
        let notice = notice("coding-agents", &card, "approvals.decide", "shop");
        assert_eq!(notice["until"], 90_000);
        assert_eq!(notice["open"], json!({"request": 4}));
        assert_eq!(notice["buttons"][1]["title"], "Hold to allow");
        assert_eq!(
            notice["buttons"][1]["press"],
            json!({"act": "approvals.decide", "id": 4, "session": "claude:s", "decision": "allow"})
        );
    }

    #[test]
    fn a_question_is_answered_with_what_was_chosen() {
        let card = json!({"id": 5, "session": "claude:s", "kind": "question", "questions": [
            {"text": "Which?", "multi": true, "options": ["a", "b"], "hints": ["first", ""]}
        ]});
        let view = sheet(&card, &[]).view(0);
        assert_eq!(view["rows"][2]["choose"]["from"][0]["sub"], "first");
        assert_eq!(view["rows"][2]["choose"]["own"], true);
        assert!(notice("m", &card, "a", "n")["buttons"] == json!([]));
        let send = view["buttons"][1]["press"].clone();
        let answered = pressed(&json!({"with": send, "chosen": {"Which?": ["a", "b"]}})).unwrap();
        assert_eq!(answered["answers"], json!({"Which?": "a, b"}));
        assert!(pressed(&json!({"with": send})).is_err());
        let denied = pressed(&json!({"with": {"decision": "deny"}, "text": "not now"})).unwrap();
        assert_eq!(denied["message"], "not now");
    }
}
