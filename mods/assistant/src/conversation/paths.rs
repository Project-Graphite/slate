use super::{special, tell::RESULT};
use crate::collect::pad::clock::Zone;
use crate::collect::people::when;
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

pub type Asked = Result<Value, String>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held {
    pub value: Value,
    pub of: Value,
    pub from: String,
}

impl Held {
    pub fn plain(value: Value) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }
}

pub type Given = BTreeMap<String, Held>;

pub struct Live<'a> {
    pub now: i64,
    pub zone: Zone,
    pub day: Option<i64>,
    pub said: String,
    pub fresh: String,
    pub recent: HashMap<String, Value>,
    pub tablet: Value,
    pub result: Value,
    pub allows: Box<dyn Fn(&str) -> bool + 'a>,
    topics: RefCell<HashMap<String, Rc<Value>>>,
    fetch: Box<dyn Fn(&str) -> Value + 'a>,
    ask: Box<dyn Fn(&Value) -> Asked + 'a>,
}

#[derive(Debug, PartialEq)]
enum Step<'a> {
    Key(&'a str),
    Each,
    Only(&'a str, &'a str, &'a str),
}

const TESTS: [&str; 6] = ["!=", " has ", " on ", ">", "<", "="];

impl<'a> Live<'a> {
    pub fn new(
        now: i64,
        fetch: impl Fn(&str) -> Value + 'a,
        ask: impl Fn(&Value) -> Asked + 'a,
    ) -> Self {
        Self {
            now,
            zone: Zone::Local,
            day: None,
            said: String::new(),
            fresh: String::new(),
            recent: HashMap::new(),
            tablet: Value::Null,
            result: Value::Null,
            allows: Box::new(|_| true),
            topics: RefCell::default(),
            fetch: Box::new(fetch),
            ask: Box::new(ask),
        }
    }

    pub fn topic(&self, name: &str) -> Rc<Value> {
        if let Some(known) = self.topics.borrow().get(name) {
            return known.clone();
        }
        let value = Rc::new(if name == "tablet" {
            self.tablet.clone()
        } else if name == RESULT {
            self.result.clone()
        } else {
            (self.fetch)(name)
        });
        self.topics
            .borrow_mut()
            .insert(name.to_owned(), value.clone());
        value
    }

    pub fn ask(&self, message: &Value) -> Asked {
        (self.ask)(message)
    }

    pub fn today(&self) -> i64 {
        self.zone.day(self.now)
    }

    pub fn moment(&self, value: &Value) -> Option<i64> {
        if let Some(number) = value.as_f64() {
            return Some(number as i64);
        }
        let text = value.as_str()?;
        let zoned = text
            .get(19..)
            .is_some_and(|rest| rest.ends_with('Z') || rest.contains(['+', '-']));
        if zoned {
            return Some(when::epoch(text)? * 1_000);
        }
        let day = when::day_of(text)?;
        let minute = text
            .get(11..16)
            .and_then(|clock| clock.split_once(':'))
            .and_then(|(hour, minute)| {
                Some(hour.parse::<i64>().ok()? * 60 + minute.parse::<i64>().ok()?)
            });
        Some(self.zone.instant(day, minute.unwrap_or_default()))
    }

    pub fn first(&self, path: &str, given: &Given) -> Value {
        self.read(path, given)
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    pub fn list(&self, path: &str, given: &Given) -> Vec<Value> {
        self.read(path, given)
            .into_iter()
            .flat_map(|found| match found {
                Value::Array(all) => all,
                other => vec![other],
            })
            .collect()
    }

    pub fn read(&self, path: &str, given: &Given) -> Vec<Value> {
        if let Some(found) = apart(path, " ?? ").into_iter().find_map(|one| {
            let found = apart(one, " + ")
                .into_iter()
                .flat_map(|one| self.walk(one, given))
                .collect::<Vec<_>>();
            (!found.is_empty()).then_some(found)
        }) {
            return found;
        }
        Vec::new()
    }

    fn walk(&self, path: &str, given: &Given) -> Vec<Value> {
        if let Some(special) = path.strip_prefix('@') {
            return special::read(self, special, given);
        }
        let (start, steps) = if let Some(rest) = path.strip_prefix("ask:") {
            let mut dots = rest
                .match_indices(['.', '['])
                .filter(|(_, found)| *found == "[" || *found == ".");
            let end = match dots.next() {
                Some((_, "[")) | None => rest.find('['),
                Some(_) => dots.next().map(|(at, _)| at),
            }
            .unwrap_or(rest.len());
            let message = serde_json::json!({"act": &rest[..end]});
            (self.ask(&message).unwrap_or_default(), steps(&rest[end..]))
        } else {
            let end = path.find(['.', '[']).unwrap_or(path.len());
            ((*self.topic(&path[..end])).clone(), steps(&path[end..]))
        };
        self.follow(start, steps, given)
    }

    pub fn walk_in(&self, start: Value, path: &str, given: &Given) -> Vec<Value> {
        self.follow(start, steps(path), given)
    }

    fn follow(&self, start: Value, steps: Vec<Step>, given: &Given) -> Vec<Value> {
        steps
            .into_iter()
            .fold(vec![start], |found, step| self.step(found, &step, given))
            .into_iter()
            .filter(|value| !value.is_null())
            .collect()
    }

    fn step(&self, found: Vec<Value>, step: &Step, given: &Given) -> Vec<Value> {
        match step {
            Step::Key(key) => found
                .into_iter()
                .flat_map(|value| match value {
                    Value::Array(all) => all,
                    other => vec![other],
                })
                .map(|mut value| value.get_mut(*key).map(Value::take).unwrap_or_default())
                .collect(),
            Step::Each => found.into_iter().flat_map(elements).collect(),
            Step::Only(field, test, wanted) => {
                let wanted = match wanted
                    .strip_prefix('{')
                    .and_then(|one| one.strip_suffix('}'))
                {
                    Some(_) => match self.fill(wanted, given) {
                        Some(value) => value,
                        None => return found.into_iter().flat_map(elements).collect(),
                    },
                    None if *wanted == "now" => self.now.into(),
                    None if *wanted == "null" => Value::Null,
                    None => (*wanted).into(),
                };
                found
                    .into_iter()
                    .flat_map(|value| {
                        if value.is_array() || walks(&value, field) {
                            elements(value)
                        } else {
                            vec![value]
                        }
                    })
                    .filter(|value| self.passes(&inside(value, field), test, &wanted))
                    .collect()
            }
        }
    }

    fn passes(&self, value: &Value, test: &str, wanted: &Value) -> bool {
        match test {
            "=" => same(value, wanted),
            "!=" if *wanted == "" => !value.is_null() && value != "",
            "!=" => !same(value, wanted),
            " has " => contains(value, wanted),
            " on " => self
                .moment(value)
                .is_some_and(|at| self.zone.day(at) == self.day.unwrap_or_else(|| self.today())),
            _ => {
                let wanted = match wanted.as_str() {
                    Some(text) => text.parse::<f64>().ok(),
                    None => wanted.as_f64(),
                };
                let value = self
                    .moment(value)
                    .map(|value| value as f64)
                    .or(value.as_f64());
                match (value, wanted) {
                    (Some(value), Some(wanted)) if test == ">" => value > wanted,
                    (Some(value), Some(wanted)) => value < wanted,
                    _ => false,
                }
            }
        }
    }

    pub fn holds(&self, condition: &(String, String, Value), given: &Given) -> bool {
        let (left, test, right) = condition;
        let value = if left.starts_with('{') {
            self.fill(left, given).unwrap_or_default()
        } else {
            self.first(left, given)
        };
        let filled = right.as_str().and_then(|text| self.fill(text, given));
        let right = filled.as_ref().unwrap_or(right);
        let there = !value.is_null()
            && value != ""
            && value.as_array().is_none_or(|all| !all.is_empty())
            && value.as_object().is_none_or(|all| !all.is_empty());
        match test.as_str() {
            "is" => same(&value, right),
            "not" => !same(&value, right),
            "has" => match right {
                Value::Bool(wanted) => there == *wanted,
                right if left.starts_with('{') => contains(&value, right),
                right => self
                    .list(left, given)
                    .iter()
                    .any(|one| contains(one, right)),
            },
            "over" => value.as_f64().unwrap_or_default() > right.as_f64().unwrap_or_default(),
            "under" => value.as_f64().unwrap_or_default() < right.as_f64().unwrap_or_default(),
            "among" => right
                .as_array()
                .is_some_and(|all| all.iter().any(|one| same(&value, one))),
            "from" => key(left)
                .and_then(|key| given.get(key))
                .is_some_and(|held| right == held.from.as_str()),
            _ => false,
        }
    }

    pub fn fill(&self, template: &str, given: &Given) -> Option<Value> {
        if key(template).is_some() {
            return self.placed(&template[1..template.len() - 1], given);
        }
        if !template.contains('{') {
            return Some(template.into());
        }
        let mut made = String::new();
        let mut rest = template;
        while let Some(at) = rest.find('{') {
            let end = at + closing(&rest[at..]);
            made.push_str(&rest[..at]);
            if let Some(value) = self.placed(&rest[at + 1..end], given) {
                made.push_str(&text(&value));
            }
            rest = &rest[end + 1..];
        }
        made.push_str(rest);
        Some(made.into())
    }

    fn placed(&self, inner: &str, given: &Given) -> Option<Value> {
        let value = if let Some(path) = inner.strip_prefix('=') {
            self.first(path, given)
        } else if inner == "new" {
            self.fresh.clone().into()
        } else if inner == "said" {
            given
                .get("said")
                .map_or_else(|| self.said.clone().into(), |held| held.value.clone())
        } else if let Some((name, field)) = inner.split_once('.') {
            let held = given.get(name)?;
            match field {
                "*" => held.of.clone(),
                _ if held.of.is_string() => held.of.clone(),
                _ => inside(&held.of, field),
            }
        } else {
            given.get(inner)?.value.clone()
        };
        (!value.is_null()).then_some(value)
    }

    pub fn message(&self, template: &Value, given: &Given) -> Value {
        match template {
            Value::String(text) => self.fill(text, given).unwrap_or_default(),
            Value::Object(map) => map
                .iter()
                .filter_map(|(name, value)| {
                    let name = self.fill(name, given)?;
                    let made = self.message(value, given);
                    (!made.is_null() || value.is_null()).then(|| (text(&name), made))
                })
                .collect::<Map<_, _>>()
                .into(),
            Value::Array(all) => all
                .iter()
                .map(|value| self.message(value, given))
                .filter(|value| !value.is_null())
                .collect(),
            other => other.clone(),
        }
    }
}

pub fn key(template: &str) -> Option<&str> {
    let inner = template.strip_prefix('{')?.strip_suffix('}')?;
    (closing(template) == template.len() - 1).then_some(inner)
}

pub fn closing(text: &str) -> usize {
    let mut open = 0_i32;
    for (at, letter) in text.char_indices() {
        match letter {
            '{' | '[' => open += 1,
            '}' | ']' => open -= 1,
            _ => {}
        }
        if open == 0 {
            return at;
        }
    }
    text.len()
}

pub fn apart<'a>(text: &'a str, by: &str) -> Vec<&'a str> {
    let (mut found, mut open, mut from) = (Vec::new(), 0_i32, 0);
    for (at, letter) in text.char_indices() {
        match letter {
            '{' | '[' => open += 1,
            '}' | ']' => open -= 1,
            _ => {}
        }
        if open == 0 && at >= from && text[at..].starts_with(by) {
            found.push(&text[from..at]);
            from = at + by.len();
        }
    }
    found.push(&text[from..]);
    found
}

fn steps(path: &str) -> Vec<Step<'_>> {
    let mut found = Vec::new();
    let mut rest = path;
    while !rest.is_empty() {
        if rest.starts_with('[') {
            let end = closing(rest);
            let inner = &rest[1..end];
            found.push(
                TESTS
                    .iter()
                    .filter_map(|test| Some((inner.find(test)?, test)))
                    .filter(|(at, _)| !inner[..*at].contains('{'))
                    .min_by_key(|(at, test)| (*at, usize::MAX - test.len()))
                    .map_or(Step::Each, |(at, test)| {
                        Step::Only(&inner[..at], test, &inner[at + test.len()..])
                    }),
            );
            rest = &rest[end + 1..];
        } else {
            let start = rest.strip_prefix('.').unwrap_or(rest);
            let end = start.find(['.', '[']).unwrap_or(start.len());
            found.push(Step::Key(&start[..end]));
            rest = &start[end..];
        }
    }
    found
}

fn walks(value: &Value, field: &str) -> bool {
    value.as_object().is_some_and(|map| {
        !map.is_empty()
            && !map.contains_key(field.split('.').next().unwrap_or_default())
            && map.values().all(Value::is_object)
    })
}

fn elements(value: Value) -> Vec<Value> {
    match value {
        Value::Array(all) => all,
        Value::Object(map) if map.values().all(Value::is_object) => map
            .into_iter()
            .map(|(id, mut one)| {
                one["id"] = id.into();
                one
            })
            .collect(),
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

pub fn inside(value: &Value, field: &str) -> Value {
    if field.is_empty() {
        return value.clone();
    }
    field
        .split('.')
        .try_fold(value, |value, key| value.get(key))
        .cloned()
        .unwrap_or_default()
}

pub fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        Value::Number(number) => match number.as_f64() {
            Some(float) if float.fract() == 0. && float.abs() < 1e15 => format!("{float:.0}"),
            _ => number.to_string(),
        },
        other => other.to_string(),
    }
}

pub fn same(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Null, Value::Null) => true,
        (Value::Null, _) | (_, Value::Null) => false,
        _ => text(one).to_lowercase() == text(other).to_lowercase(),
    }
}

fn contains(value: &Value, wanted: &Value) -> bool {
    match value {
        Value::Array(all) => all
            .iter()
            .any(|one| same(one, wanted) || same(&one["name"], wanted) || same(&one["id"], wanted)),
        Value::Object(_) => same(&value["name"], wanted) || same(&value["id"], wanted),
        Value::Null => false,
        other => text(other)
            .to_lowercase()
            .contains(&text(wanted).to_lowercase()),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::json;

    pub fn live(topics: Value) -> Live<'static> {
        let mut live = Live::new(
            1_766_678_400_000,
            move |topic| topics[topic].clone(),
            |message| Err(format!("not asked: {message}")),
        );
        live.zone = Zone::Fixed(120);
        live
    }

    pub fn given(values: Value) -> Given {
        values
            .as_object()
            .unwrap()
            .iter()
            .map(|(key, value)| {
                let held = Held {
                    value: if value.is_object() {
                        value["name"].clone()
                    } else {
                        value.clone()
                    },
                    of: value.clone(),
                    from: String::new(),
                };
                (key.clone(), held)
            })
            .collect()
    }

    #[test]
    fn a_path_finds_what_it_names() {
        let live = live(json!({
            "sonar": {"running": true, "channels": [
                {"id": "master", "volume": 40, "apps": []},
                {"id": "chat", "volume": 70, "apps": [{"name": "Discord"}]}]},
            "audio": {"output": {"volume": 12}},
            "timers": {"meetings": {"m1": {"since": 5}, "m2": {"since": 0}}},
            "calendar": {"days": [{"name": "a", "events": [{"name": "db"}]}, {"name": "b", "events": [{"name": "web"}]}]},
            "windows": {"windows": [{"title": "a = b [c]", "id": 3}]},
        }));
        let none = Given::new();
        let read = |path: &str| live.read(path, &none);
        assert_eq!(
            read("sonar[running=true].channels[id=master].volume"),
            [json!(40)]
        );
        assert_eq!(
            read("sonar[running=false].channels ?? audio.output.volume"),
            [json!(12)]
        );
        assert_eq!(read("sonar.channels[apps has Discord].id"), [json!("chat")]);
        assert_eq!(read("timers.meetings[since>0].id"), [json!("m1")]);
        assert_eq!(
            read("calendar.days[].events.name"),
            [json!("db"), json!("web")]
        );
        assert_eq!(read("nothing.here[x=1]"), Vec::<Value>::new());
        let named = given(json!({"window": {"name": "a = b [c]"}}));
        assert_eq!(
            live.read("windows.windows[title={window}].id", &named),
            [json!(3)]
        );
        assert_eq!(live.read("sonar.channels[id={channel}].id", &none).len(), 2);
    }

    #[test]
    fn a_message_carries_only_what_was_given() {
        let live = live(json!({"notes": {"notes": [{"name": "Shop", "text": "milk"}]}}));
        let given = given(
            json!({"device": {"name": "Headset", "id": "{0.1}"}, "level": 30, "note": {"name": "Shop"}, "text": "eggs"}),
        );
        assert_eq!(
            live.message(
                &json!({"act": "x", "id": "{device.id}", "value": "{level}", "mix": "{mix}", "say": "To {device}", "text": "{=notes.notes[name={note}].text}\n{text}"}),
                &given
            ),
            json!({"act": "x", "id": "{0.1}", "value": 30, "say": "To Headset", "text": "milk\neggs"})
        );
    }

    #[test]
    fn a_condition_is_checked_against_what_is_true_now() {
        let live = live(json!({
            "sonar": {"running": true, "mode": "stream", "solo": null},
            "pc": {"abilities": ["sleep", "hibernate"]},
            "home": {"entities": [{"name": "Fan", "state": "off"}]},
        }));
        let given = given(json!({"device": {"name": "Fan", "id": "fan.big"}}));
        let holds = |left: &str, test: &str, right: Value| {
            live.holds(&(left.to_owned(), test.to_owned(), right), &given)
        };
        assert!(holds("sonar.running", "is", json!(true)));
        assert!(holds("sonar.mode", "not", json!("classic")));
        assert!(holds("sonar.solo", "has", json!(false)));
        assert!(holds("pc.abilities", "has", json!("hibernate")));
        assert!(holds("{device.id}", "has", json!("fan.")));
        assert!(holds(
            "home.entities[name={device}].state",
            "among",
            json!(["on", "off"])
        ));
        assert!(!holds("pc.missing", "is", json!(false)));
    }
}
