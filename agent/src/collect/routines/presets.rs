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
    let on_air = || {
        run(
            "Set the value onair",
            json!({"act": "pushed.set", "key": "onair", "value": "{detail}"}),
        )
    };
    let told = |text: &str| vec![said("message", text), step("sound")];
    vec![
        ready("An agent needs me", when("agent"), told("{detail}")),
        ready(
            "Music page while music plays",
            when("music"),
            vec![step("page")],
        ),
        ready(
            "On air during calls",
            group("any", vec![when("mic"), when("camera")]),
            vec![on_air()],
        ),
        ready("In a meeting", when("event"), vec![on_air()]),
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
        Rule {
            rest: 60,
            ..ready(
                "A plan limit is nearly used up",
                level("quota", ">", 80.0),
                told("{detail}"),
            )
        },
        Rule {
            rest: 30,
            ..ready(
                "A review is asked of me",
                group(
                    "all",
                    vec![
                        when("review"),
                        during("days", "weekdays"),
                        during("time", "09:00-18:00"),
                    ],
                ),
                told("A review waits: {detail}"),
            )
        },
        ready("Checks failed", when("checks"), told("{detail}")),
        ready("A website is down", when("website"), told("{detail}")),
        ready("A print is finished", when("printer"), told("{detail}")),
        ready(
            "Someone is at the door",
            Condition {
                name: "doorbell".to_owned(),
                op: "on".to_owned(),
                ..when("pushed")
            },
            told("Someone is at the door"),
        ),
        Rule {
            rest: 60,
            ..ready(
                "It is too warm",
                Condition {
                    name: "temperature".to_owned(),
                    ..level("pushed", ">", 28.0)
                },
                told("It is {detail} °C"),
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
