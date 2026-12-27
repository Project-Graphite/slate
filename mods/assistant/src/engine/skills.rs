use super::grammar::{UNDO, grammar};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

pub const SYSTEM: &str = "You run a device for the person who talks to you. You get a list of what can be done, names that are known, sometimes what was done before, and what was said. Answer with the number of what the person wants and its values, joined by ; when it is more than one. Answer undo to take the last thing back, and none when nothing in the list is wanted.";
pub const APART: &str = " ; ";

const LISTED: usize = 8;
const LONGEST: usize = 10;
const MOST_PARTS: usize = 3;
const FROM_OTHERS: usize = 3;
const GAP: f32 = 0.2;
const CLEAR: f32 = 0.9;
const CLEAR_BY: f32 = 0.04;
const WHOLE: usize = 4;
const NAME_FITS: f32 = 0.08;
const NAME_MISSING: f32 = 0.12;
const NAME_HELPS: f32 = 0.04;
const FINE: f32 = 127.;
const JOINTS: [&str; 4] = ["and", "then", "plus", "also"];

pub type View = Vec<i8>;
pub type Views = HashMap<String, View>;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Value {
    pub key: String,
    pub is: String,
    pub shape: String,
    pub about: String,
    pub kind: String,
    pub needed: bool,
    pub sought: bool,
    pub choices: Vec<String>,
}

impl Value {
    fn named(&self) -> bool {
        self.is == "name"
    }

    pub fn silent(&self) -> bool {
        self.shape.is_empty()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Skill {
    pub id: String,
    pub means: String,
    pub values: Vec<Value>,
    pub say: Vec<String>,
    pub yields: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    #[serde(default)]
    pub with: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Before {
    pub said: String,
    pub steps: Vec<Step>,
    pub asked: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Request {
    pub text: String,
    pub before: Option<Before>,
    pub known: BTreeMap<String, Vec<String>>,
    pub only: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Understood {
    pub steps: Vec<Step>,
    pub undo: bool,
    pub near: Vec<String>,
    pub sure: f32,
    pub like: f32,
}

pub struct Told {
    pub text: String,
    pub sure: f32,
}

pub type Exchange = (String, String);

#[derive(Debug, PartialEq)]
pub enum Talks {
    Ready,
    Missing,
    Coming(u8),
    Failed(String),
}

pub trait Mind: Send + Sync {
    fn read(&self, sentences: &[&str]) -> Result<Vec<Vec<f32>>, String>;
    fn answer(&self, prompt: &str, grammar: &str) -> Result<Told, String>;

    fn views(&self, sentences: &[String]) -> Result<Views, String> {
        let all = sentences.iter().map(String::as_str).collect::<Vec<_>>();
        let views = self.read(&all)?.into_iter().map(|view| small(&view));
        Ok(sentences.iter().cloned().zip(views).collect())
    }

    fn wake(&self) -> Result<(), String> {
        Ok(())
    }

    fn check(&self) -> Result<(), String> {
        Ok(())
    }

    fn rest(&self, _after: Duration) {}

    fn talks(&self) -> Talks {
        Talks::Missing
    }

    fn fetch_talk(&self) {}

    fn drop_talk(&self) -> Result<(), String> {
        Ok(())
    }

    fn wake_talk(&self) -> Result<(), String> {
        Ok(())
    }

    fn talk(&self, _system: &str, _before: &[Exchange], _said: &str) -> Result<String, String> {
        Err("There is no language model to talk with".to_owned())
    }
}

pub fn sentences(asked: &Request) -> Vec<&str> {
    let before = asked.before.iter().flat_map(|before| {
        let values = before.steps.iter().flat_map(|step| step.with.values());
        std::iter::once(&before.said).chain(values)
    });
    std::iter::once(&asked.text)
        .chain(before)
        .map(String::as_str)
        .collect()
}

fn in_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn parts(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut from = 0;
    let mut word = None;
    for (at, letter) in text.char_indices().chain([(text.len(), ' ')]) {
        if in_word(letter) {
            word.get_or_insert(at);
            continue;
        }
        if let Some(start) = word.take()
            && JOINTS
                .iter()
                .any(|joint| text[start..at].eq_ignore_ascii_case(joint))
        {
            found.push(&text[from..start]);
            from = at;
        }
        if letter == ',' {
            found.push(&text[from..at]);
            from = at + 1;
        }
    }
    found.push(&text[from..]);
    found
}

fn short(text: &str) -> bool {
    text.trim().matches(' ').count() < WHOLE - 1
}

fn find(text: &str, words: &str) -> Option<usize> {
    let same = |at: usize| {
        let mut left = text[at..].chars().flat_map(char::to_lowercase);
        words
            .chars()
            .flat_map(char::to_lowercase)
            .all(|letter| left.next() == Some(letter))
    };
    text.char_indices().map(|(at, _)| at).find(|at| same(*at))
}

fn masked(text: &str, words: &str, kind: &str) -> String {
    let mut left = text;
    let mut made = String::new();
    while let Some(at) = find(left, words) {
        let end = at
            + left[at..]
                .chars()
                .take(words.chars().count())
                .map(char::len_utf8)
                .sum::<usize>();
        let alone = !left[..at].chars().next_back().is_some_and(in_word)
            && !left[end..].chars().next().is_some_and(in_word)
            && !(at == 0 && made.chars().next_back().is_some_and(in_word));
        made += &left[..at];
        made += if alone { kind } else { &left[at..end] };
        left = &left[end..];
    }
    made + left
}

fn valued(answer: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::<(&str, &str)>::new();
    let mut left = answer;
    while let Some((key, rest)) = left.split_once('=') {
        let end = rest
            .match_indices(", ")
            .map(|(at, _)| at)
            .find(|at| {
                rest[at + 2..].split_once('=').is_some_and(|(key, _)| {
                    !key.is_empty()
                        && key
                            .chars()
                            .all(|letter| letter.is_ascii_lowercase() || letter == '_')
                })
            })
            .unwrap_or(rest.len());
        found.push((key.trim_start_matches([',', ' ']), &rest[..end]));
        left = &rest[end..];
    }
    found
}

pub fn small(view: &[f32]) -> View {
    view.iter().map(|one| (one * FINE).round() as i8).collect()
}

fn likeness(view: &View, wanted: &[f32]) -> f32 {
    let sum = view
        .iter()
        .zip(wanted)
        .map(|(one, other)| f32::from(*one) * other)
        .sum::<f32>();
    sum / FINE
}

impl Skill {
    fn line(&self) -> String {
        let shapes = self
            .values
            .iter()
            .filter(|value| !value.silent())
            .map(|value| value.shape.as_str())
            .collect::<Vec<_>>();
        self.with_told(&shapes.join(", "))
    }

    fn with_told(&self, told: &str) -> String {
        let means = self.means.strip_suffix('.').unwrap_or(&self.means);
        if told.is_empty() {
            means.to_owned()
        } else {
            format!("{means} ({told})")
        }
    }

    fn done(&self, with: &BTreeMap<String, String>) -> String {
        let told = self
            .values
            .iter()
            .filter(|value| !value.silent())
            .filter_map(|value| Some(format!("{}={}", value.key, with.get(&value.key)?)))
            .collect::<Vec<_>>();
        self.with_told(&told.join(", "))
    }

    fn kind_of(&self, key: &str) -> Option<&str> {
        let value = self.values.iter().find(|value| value.key == key)?;
        Some(value.kind.as_str()).filter(|kind| !kind.is_empty())
    }

    fn seeks(&self, key: &str) -> bool {
        self.values
            .iter()
            .any(|value| value.key == key && value.sought)
    }

    pub fn examples(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        std::iter::once(self.means.clone())
            .chain(
                self.say
                    .iter()
                    .flat_map(|example| [false, true].map(|sought| self.unmarked(example, sought))),
            )
            .filter(|example| seen.insert(example.clone()))
            .collect()
    }

    fn unmarked(&self, example: &str, sought: bool) -> String {
        let mut made = String::new();
        let mut left = example;
        while let Some((before, rest)) = left.split_once('[') {
            made += before;
            match rest.split_once(']').and_then(|(inside, after)| {
                let (key, said) = inside.split_once(':')?;
                let named = self.kind_of(key).filter(|_| !(sought && self.seeks(key)));
                Some((named.unwrap_or(said), after))
            }) {
                Some((said, after)) => {
                    made += said;
                    left = after;
                }
                None => {
                    made.push('[');
                    left = rest;
                }
            }
        }
        made + left
    }
}

pub struct Skills {
    skills: Vec<Skill>,
    examples: Vec<Vec<View>>,
}

impl Skills {
    pub fn new(skills: Vec<Skill>, views: &Views) -> Self {
        let examples = skills
            .iter()
            .map(|skill| {
                let all = skill.examples();
                all.iter()
                    .filter_map(|one| views.get(one))
                    .cloned()
                    .collect()
            })
            .collect();
        Self { skills, examples }
    }

    fn skill(&self, id: &str) -> Option<&Skill> {
        self.skills.iter().find(|skill| skill.id == id)
    }

    fn scored(
        &self,
        asked: &Request,
        text: &str,
        mind: &dyn Mind,
    ) -> Result<Vec<(&Skill, f32)>, String> {
        let have = asked.known.values().flatten().collect::<HashSet<_>>();
        let mut known = asked.known.iter().collect::<Vec<_>>();
        known.sort_by_key(|(words, _)| std::cmp::Reverse(words.chars().count()));
        let kinds = have.iter().copied().collect::<Vec<_>>();
        let here = known
            .iter()
            .filter(|(words, _)| find(text, words).is_some());
        let here = here.map(|(_, of)| *of).collect::<Vec<_>>();
        let hidden = kinds.iter().map(|kind| {
            known.iter().fold(text.to_owned(), |text, (words, of)| {
                let one = of.iter().find(|one| one == kind).or(of.first());
                masked(&text, words, one.map_or("", String::as_str))
            })
        });
        let wanted = std::iter::once(text.to_owned())
            .chain(hidden)
            .collect::<Vec<_>>();
        let wanted = mind.read(&wanted.iter().map(String::as_str).collect::<Vec<_>>())?;
        let mut scored = self
            .skills
            .iter()
            .zip(&self.examples)
            .map(|(skill, views)| {
                let named = || {
                    let values = skill.values.iter();
                    values.filter(|value| value.named() && !value.sought)
                };
                let fits = kinds
                    .iter()
                    .zip(&wanted[1..])
                    .filter(|(kind, _)| named().any(|value| value.kind == ***kind))
                    .map(|(_, want)| want);
                let fits = fits.chain(&wanted[..1]).collect::<Vec<_>>();
                let best = views
                    .iter()
                    .flat_map(|view| fits.iter().map(move |want| likeness(view, want)))
                    .fold(-1., f32::max);
                let left = |of: &Vec<String>| skill.yields.iter().any(|kind| of.contains(kind));
                let own = |of: &Vec<String>| named().any(|value| of.contains(&value.kind));
                let yields =
                    here.iter().any(|of| left(of)) && here.iter().all(|of| left(of) || !own(of));
                let more = if yields {
                    -1.
                } else if named().any(|value| value.needed) {
                    if named().any(|value| value.needed && have.contains(&value.kind)) {
                        NAME_FITS
                    } else {
                        -NAME_MISSING
                    }
                } else if named().any(|value| have.contains(&value.kind)) {
                    NAME_HELPS
                } else {
                    0.
                };
                (skill, best + more)
            })
            .collect::<Vec<_>>();
        scored.sort_by(|(_, one), (_, other)| other.total_cmp(one));
        Ok(scored)
    }

    fn listed(
        &self,
        asked: &Request,
        scored: &[(&Skill, f32)],
        mind: &dyn Mind,
    ) -> Result<(Vec<&Skill>, f32), String> {
        let near = |scored: &[(&Skill, f32)], most: usize| {
            let least = scored.first().map_or(0., |(_, best)| best - GAP);
            scored
                .iter()
                .take(most)
                .filter(|(_, score)| *score >= least)
                .map(|(skill, _)| skill.id.clone())
                .collect::<Vec<_>>()
        };
        let mut ids = asked
            .before
            .iter()
            .flat_map(|before| before.steps.iter().map(|step| step.id.clone()))
            .collect::<Vec<_>>();
        ids.extend(near(scored, LISTED));
        let mut others = parts(&asked.text);
        others.retain(|part| !part.trim().is_empty());
        let mut others = others
            .iter()
            .filter(|_| others.len() > 1)
            .take(MOST_PARTS)
            .map(|part| (*part).to_owned())
            .collect::<Vec<_>>();
        if let Some(before) = &asked.before {
            others.push(format!("{} {}", before.said, asked.text));
        }
        let mut like = scored.first().map_or(0., |(_, score)| *score);
        for (at, other) in others.iter().enumerate() {
            let scored = self.scored(asked, other, mind)?;
            if asked.before.is_none() || at + 1 < others.len() || short(&asked.text) {
                like = scored.first().map_or(like, |(_, score)| score.max(like));
            }
            ids.extend(near(&scored, FROM_OTHERS));
        }
        let mut seen = HashSet::new();
        let list = ids
            .iter()
            .filter(|id| seen.insert(id.as_str()))
            .filter_map(|id| self.skill(id))
            .take(LONGEST)
            .collect();
        Ok((list, like))
    }

    fn told(&self, before: &Before) -> String {
        let done = before
            .steps
            .iter()
            .filter_map(|step| Some(self.skill(&step.id)?.done(&step.with)))
            .collect::<Vec<_>>()
            .join(APART);
        let asked = before.asked.as_ref().and_then(|key| {
            let skill = self.skill(&before.steps.first()?.id)?;
            skill.values.iter().find(|value| value.key == *key)
        });
        let asked = asked.map_or(String::new(), |value| {
            format!("asked {} for: ", value.about)
        });
        format!("\"{}\" -> {asked}{done}", before.said)
    }

    fn prompt(&self, asked: &Request, list: &[&Skill]) -> String {
        let kinds = list
            .iter()
            .flat_map(|skill| &skill.values)
            .filter(|value| value.named())
            .map(|value| &value.kind)
            .collect::<HashSet<_>>();
        let known = asked
            .known
            .iter()
            .filter_map(|(words, of)| {
                let of = of
                    .iter()
                    .filter(|kind| kinds.contains(kind))
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                (!of.is_empty()).then(|| format!("{words} = {}", of.join(", ")))
            })
            .collect::<Vec<_>>();
        let mut lines = list
            .iter()
            .enumerate()
            .map(|(at, skill)| format!("{} {}", at + 1, skill.line()))
            .collect::<Vec<_>>();
        if !known.is_empty() {
            lines.push(format!("Known: {}", known.join(APART)));
        }
        if let Some(before) = &asked.before {
            lines.push(format!("Before: {}", self.told(before)));
        }
        lines.push(format!("Said: {}", asked.text));
        lines.join("\n")
    }

    fn clear(&self, asked: &Request, scored: &[(&Skill, f32)]) -> Option<Understood> {
        let leans = asked.before.is_some() && short(&asked.text);
        let (skill, score) = scored.first()?;
        let lonely = scored
            .get(1)
            .is_none_or(|(_, second)| score - second >= CLEAR_BY);
        (!leans
            && parts(&asked.text).len() == 1
            && *score >= CLEAR
            && lonely
            && skill.values.iter().all(Value::silent))
        .then(|| Understood {
            steps: vec![Step {
                id: skill.id.clone(),
                with: heard(skill, asked, BTreeMap::new()),
            }],
            undo: false,
            near: scored
                .iter()
                .take(LISTED)
                .map(|(skill, _)| skill.id.clone())
                .collect(),
            sure: score.min(1.),
            like: *score,
        })
    }

    pub fn understand(&self, asked: &Request, mind: &dyn Mind) -> Result<Understood, String> {
        let (list, like) = if asked.only.is_empty() {
            let scored = self.scored(asked, &asked.text, mind)?;
            if let Some(clear) = self.clear(asked, &scored) {
                return Ok(clear);
            }
            self.listed(asked, &scored, mind)?
        } else {
            let only = asked.only.iter().filter_map(|id| self.skill(id));
            (only.collect(), 1.)
        };
        let told = mind.answer(&self.prompt(asked, &list), &grammar(asked, &list))?;
        let steps = told
            .text
            .split(APART)
            .filter_map(|step| {
                let (number, values) = step.trim().split_once(' ').unwrap_or((step.trim(), ""));
                let skill = list.get(number.parse::<usize>().ok()?.checked_sub(1)?)?;
                let with = valued(values)
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), as_said(value, asked)))
                    .collect();
                Some(Step {
                    id: skill.id.clone(),
                    with: heard(skill, asked, with),
                })
            })
            .collect();
        Ok(Understood {
            steps,
            undo: told.text == UNDO,
            near: list.iter().map(|skill| skill.id.clone()).collect(),
            sure: told.sure,
            like,
        })
    }
}

fn as_said(value: &str, asked: &Request) -> String {
    sentences(asked)
        .into_iter()
        .find_map(|said| {
            let at = find(said, value)?;
            Some(said[at..].chars().take(value.chars().count()).collect())
        })
        .unwrap_or_else(|| value.to_owned())
}

fn heard(
    skill: &Skill,
    asked: &Request,
    mut with: BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    for value in skill
        .values
        .iter()
        .filter(|value| value.silent() && value.named())
    {
        if let Some((words, _)) = asked
            .known
            .iter()
            .find(|(_, kinds)| kinds.contains(&value.kind))
            && !with.contains_key(&value.key)
        {
            with.insert(value.key.clone(), words.clone());
        }
    }
    with
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::{DefaultHasher, Hash, Hasher};

    struct Bag(&'static str);

    fn view(sentence: &str) -> Vec<f32> {
        let mut view = vec![0.; 384];
        for word in sentence.to_lowercase().split(|one: char| !in_word(one)) {
            let mut hash = DefaultHasher::new();
            word.hash(&mut hash);
            view[(hash.finish() % 384) as usize] = 1.;
        }
        let length = view.iter().sum::<f32>().sqrt();
        view.iter().map(|one| one / length).collect()
    }

    impl Mind for Bag {
        fn read(&self, sentences: &[&str]) -> Result<Vec<Vec<f32>>, String> {
            Ok(sentences.iter().map(|one| view(one)).collect())
        }

        fn answer(&self, _: &str, _: &str) -> Result<Told, String> {
            Ok(Told {
                text: self.0.to_owned(),
                sure: 0.9,
            })
        }
    }

    fn known() -> Skills {
        let skills = serde_json::from_value::<Vec<Skill>>(serde_json::json!([
            {
                "id": "play", "means": "Play music.",
                "values": [
                    {"key": "what", "is": "text", "shape": "what: text", "about": "What to play", "needed": true},
                    {"key": "room", "is": "name", "shape": "room: room or none", "about": "Where it plays", "kind": "room"},
                ],
                "say": ["play some [what:jazz]", "put on [what:the radio] in the [room:kitchen]"],
            },
            {
                "id": "dim", "means": "Turn a light down",
                "values": [
                    {"key": "light", "is": "name", "shape": "light: light", "about": "Which light", "kind": "light", "needed": true},
                    {"key": "level", "is": "number", "shape": "level: number", "about": "How bright"},
                ],
                "say": ["dim the [light:lamp]", "make the [light:bedroom] darker"],
            },
            {
                "id": "?level", "means": "tell how loud the music is",
                "values": [{"key": "room", "is": "name", "kind": "room"}],
                "say": ["how loud is it", "what is the volume"],
            },
        ]))
        .unwrap();
        let views = skills
            .iter()
            .flat_map(Skill::examples)
            .map(|one| (one.clone(), small(&view(&one))))
            .collect();
        Skills::new(skills, &views)
    }

    fn request(text: &str, known: &[(&str, &[&str])]) -> Request {
        Request {
            text: text.to_owned(),
            known: known
                .iter()
                .map(|(words, kinds)| {
                    let kinds = kinds.iter().map(|kind| (*kind).to_owned()).collect();
                    ((*words).to_owned(), kinds)
                })
                .collect(),
            ..Request::default()
        }
    }

    fn step(id: &str, with: &[(&str, &str)]) -> Step {
        Step {
            id: id.to_owned(),
            with: with
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    fn listed(asked: &Request) -> Vec<String> {
        let known = known();
        let mind = Bag("none");
        known.understand(asked, &mind).unwrap().near
    }

    #[test]
    fn a_request_is_put_as_the_model_learned_it() {
        let known = known();
        let asked = Request {
            before: Some(Before {
                said: "put on some jazz".to_owned(),
                steps: vec![step("play", &[("what", "jazz")])],
                asked: Some("room".to_owned()),
            }),
            ..request(
                "Play it in the kitchen.",
                &[("kitchen", &["room", "light"])],
            )
        };
        assert_eq!(
            known.prompt(&asked, &known.skills.iter().collect::<Vec<_>>()),
            "1 Play music (what: text, room: room or none)\n\
             2 Turn a light down (light: light, level: number)\n\
             3 tell how loud the music is\n\
             Known: kitchen = room, light\n\
             Before: \"put on some jazz\" -> asked Where it plays for: Play music (what=jazz)\n\
             Said: Play it in the kitchen."
        );
    }

    #[test]
    fn the_likeliest_skills_are_listed_first() {
        let lamp = request("make the lamp darker", &[("lamp", &["light"])]);
        assert_eq!(listed(&lamp)[0], "dim");
        let after = Request {
            before: Some(Before {
                said: "put on some jazz".to_owned(),
                steps: vec![step("play", &[])],
                asked: None,
            }),
            ..request("something else", &[])
        };
        assert_eq!(listed(&after)[0], "play");
        let only = Request {
            only: vec!["play".to_owned()],
            ..lamp
        };
        assert_eq!(listed(&only), ["play"]);
    }

    #[test]
    fn a_skill_yields_when_a_name_of_that_kind_is_said() {
        let mut skills = known();
        skills.skills[0].yields = vec!["light".to_owned()];
        let jazz = request("put on some jazz", &[("jazz", &["light"])]);
        let near = |skills: &Skills| skills.understand(&jazz, &Bag("none")).unwrap().near;
        assert_eq!(near(&known())[0], "play");
        assert_ne!(near(&skills)[0], "play");
        let both = request("put on some jazz and dim the lamp", &[("lamp", &["light"])]);
        let near = skills.understand(&both, &Bag("none")).unwrap().near;
        assert!(near.contains(&"play".to_owned()));
    }

    #[test]
    fn an_answer_becomes_steps() {
        let known = known();
        let asked = Request {
            only: vec!["play".to_owned(), "dim".to_owned()],
            ..request(
                "put on Jazz in the kitchen and dim the lamp to twenty",
                &[("kitchen", &["room"]), ("lamp", &["light"])],
            )
        };
        let steps = |told| known.understand(&asked, &Bag(told)).unwrap().steps;
        assert_eq!(
            steps("1 what=jazz, room=kitchen ; 2 light=lamp, level=20"),
            [
                step("play", &[("what", "Jazz"), ("room", "kitchen")]),
                step("dim", &[("light", "lamp"), ("level", "20")]),
            ]
        );
        assert!(steps("none").is_empty());
        assert!(known.understand(&asked, &Bag("undo")).unwrap().undo);
    }

    #[test]
    fn a_sure_match_needs_no_language_model_and_brings_the_name_it_heard() {
        let sure = known()
            .understand(
                &request("how loud is it", &[("kitchen", &["room"])]),
                &Bag("none"),
            )
            .unwrap();
        assert_eq!(sure.steps, [step("?level", &[("room", "kitchen")])]);
    }

    #[test]
    fn a_name_is_hidden_only_where_it_stands_alone() {
        assert_eq!(
            masked("Lamp the lamps lamp", "lamp", "light"),
            "light the lamps light"
        );
        assert_eq!(masked("İ lamp", "lamp", "light"), "İ light");
        assert_eq!(
            parts("jazz, and the hand then"),
            ["jazz", " ", " the hand ", ""]
        );
    }

    #[test]
    fn only_what_was_said_can_be_answered() {
        let known = known();
        let list = known.skills.iter().take(2).collect::<Vec<_>>();
        let grammar = grammar(&request("Dim it, to thirty five!", &[]), &list);
        let lines = grammar.lines().collect::<Vec<_>>();
        for line in [
            "root ::= \"none\" | step (\" ; \" step (\" ; \" step (\" ; \" step)?)?)?",
            "step ::= \"1\" (\" \" (s1-0 | s1-1))? | \"2\" (\" \" (s2-0 | s2-1))?",
            "s1-0 ::= \"what=\" words (\", \" (s1-1))?",
            "w0-1 ::= [iI] [tT] (\",\"? \" \" w0-2)?",
            "w0-4 ::= [fF] [iI] [vV] [eE]",
        ] {
            assert!(lines.contains(&line), "{line} is not in\n{grammar}");
        }
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("number ::=") && line.contains("\"35\""))
        );
        assert!(!grammar.contains(UNDO));
    }
}
