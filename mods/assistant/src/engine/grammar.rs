use super::numbers::numbers_in;
use super::skills::{Request, Skill, Value, sentences};

pub const UNDO: &str = "undo";
const MOST_STEPS: usize = 4;
const STEADY: [f64; 13] = [
    0., 1., 2., 5., 10., 20., 25., 50., 75., 100., 120., 360., 0.5,
];

struct Rules(Vec<(String, String)>);

impl Rules {
    fn once(&mut self, name: &str, rule: impl FnOnce(&mut Self) -> String) -> String {
        if !self.0.iter().any(|(known, _)| known == name) {
            let rule = rule(self);
            self.0.push((name.to_owned(), rule));
        }
        name.to_owned()
    }
}

fn literal(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn any_case(word: &str) -> String {
    word.chars()
        .map(|letter| {
            let small = letter.to_lowercase().to_string();
            let large = letter.to_uppercase().to_string();
            if small == large || small.chars().count() != 1 || large.chars().count() != 1 {
                literal(&letter.to_string())
            } else {
                format!("[{small}{large}]")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn either(all: impl IntoIterator<Item = String>) -> String {
    format!("({})", joined(all))
}

fn joined(all: impl IntoIterator<Item = String>) -> String {
    all.into_iter().collect::<Vec<_>>().join(" | ")
}

fn once_each(mut all: Vec<f64>) -> Vec<f64> {
    let mut seen = Vec::new();
    all.retain(|one| {
        let fresh = !seen.contains(one);
        seen.push(*one);
        fresh
    });
    all
}

fn heard(asked: &Request) -> Vec<f64> {
    let mut found = numbers_in(&asked.text);
    if let Some(before) = &asked.before {
        found.extend(numbers_in(&before.said));
        found.extend(
            before
                .steps
                .iter()
                .flat_map(|step| step.with.values())
                .flat_map(|value| numbers_in(value)),
        );
    }
    once_each(found)
}

pub fn bare(word: &str) -> &str {
    word.trim_start_matches(|letter: char| !letter.is_alphanumeric())
        .trim_end_matches(|letter: char| !letter.is_alphanumeric() && !"%°".contains(letter))
}

fn words(asked: &Request, rules: &mut Rules) -> String {
    let mut starts = Vec::new();
    for (line, sentence) in sentences(asked).iter().enumerate() {
        let words = sentence
            .split_whitespace()
            .filter(|word| !bare(word).is_empty())
            .collect::<Vec<_>>();
        for (at, word) in words.iter().enumerate().rev() {
            let bare = bare(word);
            let after = &word[word.find(bare).unwrap_or_default() + bare.len()..];
            let next = if at + 1 == words.len() {
                String::new()
            } else {
                let mark = if after.is_empty() {
                    String::new()
                } else {
                    format!("{}? ", literal(after))
                };
                format!(" ({mark}\" \" w{line}-{})?", at + 1)
            };
            rules
                .0
                .push((format!("w{line}-{at}"), any_case(bare) + &next));
        }
        starts.extend((0..words.len()).map(|at| format!("w{line}-{at}")));
    }
    if starts.is_empty() {
        "\"-\"".to_owned()
    } else {
        joined(starts)
    }
}

fn rule(asked: &Request, value: &Value, rules: &mut Rules) -> String {
    let words = |rules: &mut Rules| rules.once("words", |rules| words(asked, rules));
    match value.is.as_str() {
        "choice" => either(value.choices.iter().map(|choice| literal(choice))),
        "number" => rules.once("number", |_| {
            let mut all = heard(asked);
            all.extend(STEADY);
            let all = once_each(all).into_iter();
            format!(
                "\"-\"? {}",
                either(all.map(|one| literal(&one.to_string())))
            )
        }),
        "length" => rules.once("length", |rules| {
            let mut all = heard(asked);
            all.push(0.);
            format!(
                "{} | \"-\"? {} \" \" (\"seconds\" | \"minutes\" | \"hours\")",
                words(rules),
                either(all.into_iter().map(|one| literal(&one.to_string())))
            )
        }),
        "clock" => rules.once("clock", |rules| {
            format!("{} | [0-2] [0-9] \":\" [0-5] [0-9]", words(rules))
        }),
        _ => words(rules),
    }
}

pub fn grammar(asked: &Request, list: &[&Skill]) -> String {
    let mut rules = Rules(Vec::new());
    let mut steps = Vec::new();
    for (number, skill) in list.iter().enumerate() {
        let number = number + 1;
        let values = skill
            .values
            .iter()
            .filter(|value| !value.silent())
            .collect::<Vec<_>>();
        let names = |from: usize| (from..values.len()).map(move |at| format!("s{number}-{at}"));
        for at in (0..values.len()).rev() {
            let later = joined(names(at + 1));
            let value = rule(asked, values[at], &mut rules);
            let key = literal(&format!("{}=", values[at].key));
            let more = if later.is_empty() {
                String::new()
            } else {
                format!(" (\", \" ({later}))?")
            };
            rules
                .0
                .push((format!("s{number}-{at}"), format!("{key} {value}{more}")));
        }
        let first = joined(names(0));
        let first = if first.is_empty() {
            first
        } else {
            format!(" (\" \" ({first}))?")
        };
        steps.push(literal(&number.to_string()) + &first);
    }
    rules.0.push(("step".to_owned(), joined(steps)));
    let more = format!(
        "step{}{}",
        " (\" ; \" step".repeat(MOST_STEPS - 1),
        ")?".repeat(MOST_STEPS - 1)
    );
    let root = if !asked.only.is_empty() {
        "step".to_owned()
    } else if asked.before.is_some() {
        format!("\"none\" | \"{UNDO}\" | {more}")
    } else {
        format!("\"none\" | {more}")
    };
    rules.0.push(("root".to_owned(), root));
    rules
        .0
        .iter()
        .map(|(name, rule)| format!("{name} ::= {rule}\n"))
        .collect()
}
