use super::rules::{Condition, Rule, Step};
use serde_json::json;

fn when(kind: &str) -> Condition {
    Condition {
        kind: kind.to_owned(),
        ..Condition::default()
    }
}

fn level(kind: &str, op: &str, value: f64) -> Condition {
    Condition {
        op: op.to_owned(),
        value: Some(value),
        ..when(kind)
    }
}

fn during(kind: &str, arg: &str) -> Condition {
    Condition {
        arg: arg.to_owned(),
        ..when(kind)
    }
}

fn group(kind: &str, of: Vec<Condition>) -> Condition {
    Condition { of, ..when(kind) }
}

fn step(kind: &str) -> Step {
    Step {
        kind: kind.to_owned(),
        ..Step::default()
    }
}

fn said(kind: &str, text: &str) -> Step {
    Step {
        text: text.to_owned(),
        ..step(kind)
    }
}

fn run(label: &str, run: serde_json::Value) -> Step {
    Step {
        label: label.to_owned(),
        run,
        ..step("run")
    }
}

fn ready(name: &str, when: Condition, then: Vec<Step>) -> Rule {
    Rule {
        name: name.to_owned(),
        when: Some(when),
        then,
        ..Rule::default()
    }
}

pub fn presets() -> Vec<Rule> {
    let told = |text: &str| vec![said("message", text), step("sound")];
    vec![
        ready(
            "Music page while music plays",
            when("music"),
            vec![step("page")],
        ),
        Rule {
            rest: 5,
            ..ready(
                "An event is about to start",
                level("soon", "", 5.0),
                told("{detail} starts soon"),
            )
        },
        Rule {
            hold: 30,
            rest: 15,
            ..ready(
                "The CPU is busy",
                level("cpu", ">", 90.0),
                vec![said("notify", "{detail} for a while")],
            )
        },
        ready(
            "Dim when I am away",
            level("idle", "", 5.0),
            vec![step("dim")],
        ),
        ready(
            "A calm page when I am away",
            level("idle", "", 10.0),
            vec![step("page")],
        ),
        ready(
            "Evenings",
            during("time", "22:00-07:00"),
            vec![step("page")],
        ),
        ready("Dim after sunset", when("sundown"), vec![step("dim")]),
        ready(
            "Workday mornings",
            group(
                "all",
                vec![during("time", "08:30-09:30"), during("days", "weekdays")],
            ),
            vec![step("page")],
        ),
        ready(
            "Pause what plays when I lock the PC",
            group("all", vec![when("locked"), when("music")]),
            vec![run("Play or pause", json!({"act": "media.toggle"}))],
        ),
        Rule {
            rest: 240,
            ..ready(
                "A battery is low",
                level("battery", "<", 15.0),
                vec![
                    said("notify", "{detail}. Time to charge"),
                    said("message", "{detail}. Time to charge"),
                ],
            )
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ready_rule_is_complete_once_its_page_is_chosen() {
        for mut rule in presets() {
            for step in rule.then.iter_mut().filter(|step| step.kind == "page") {
                step.page = "home".to_owned();
            }
            assert_eq!(rule.check(), Ok(()), "{}", rule.name);
        }
    }
}
