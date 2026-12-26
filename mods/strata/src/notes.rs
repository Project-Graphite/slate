use crate::Kept;
use crate::calendar::Strata;
use crate::when::{date, day_of};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use slate_mod::Slate;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, RandomState};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(5 * 60);
const QUIET: Duration = Duration::from_secs(2);
const NAME: usize = 80;
const LINE: usize = 500;
const PAGE: usize = 10_000;
const ITEMS: usize = 200;
const LONGEST: usize = 100_000;

#[derive(Clone, Deserialize)]
#[serde(default)]
struct Item {
    id: String,
    text: String,
    done: bool,
}

impl Default for Item {
    fn default() -> Self {
        Self {
            id: fresh(),
            text: String::new(),
            done: false,
        }
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Note {
    id: String,
    name: String,
    text: String,
    checklist: bool,
    items: Vec<Item>,
    daily: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Habit {
    id: String,
    name: String,
    per_week: i64,
    recent: Vec<bool>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct NoteLink {
    id: String,
    title: String,
    text: String,
    name: String,
    body: String,
    brought: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct HabitLink {
    id: String,
    name: String,
    per_week: i64,
    days: BTreeSet<i64>,
    brought: bool,
}

trait Linked {
    fn there(&self) -> &str;
}

impl Linked for NoteLink {
    fn there(&self) -> &str {
        &self.id
    }
}

impl Linked for HabitLink {
    fn there(&self) -> &str {
        &self.id
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Links {
    account: String,
    notes_book: String,
    habits_book: String,
    notes: BTreeMap<String, NoteLink>,
    habits: BTreeMap<String, HabitLink>,
}

struct Book {
    path: PathBuf,
    links: Links,
}

impl Book {
    fn open(slate: &Slate) -> Result<Self, String> {
        let path = slate.folder.join("links.json");
        let links = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| format!("links.json is unreadable: {error}"))?,
            Err(error) if error.kind() == ErrorKind::NotFound => Links::default(),
            Err(error) => return Err(format!("links.json is unreadable: {error}")),
        };
        Ok(Self { path, links })
    }

    fn fit(&mut self, strata: &Strata, notes: &Value, habits: &Value) -> Result<(), String> {
        let links = &mut self.links;
        let account = strata.account();
        let moved = links.account != account;
        if moved && !links.account.is_empty() {
            let there = |path: &str| -> Result<BTreeSet<String>, String> {
                let listed = strata.send("GET", path, None)?;
                listed.as_array().into_iter().flatten().map(id_of).collect()
            };
            let mut same = false;
            if !links.notes.is_empty() {
                let there = there("me/notes?kind=quick")?;
                same = links.notes.values().any(|link| there.contains(&link.id));
            }
            if !same && !links.habits.is_empty() {
                let there = there("me/habits")?;
                same = links.habits.values().any(|link| there.contains(&link.id));
            }
            if !same {
                links.notes.clear();
                links.habits.clear();
            }
        }
        links.account = account;
        let restored = |topic: &Value, known: &str| {
            topic["book"]
                .as_str()
                .filter(|book| *book != known)
                .map(str::to_owned)
        };
        let found = |all: &Value, id: &str| {
            all.as_array()
                .into_iter()
                .flatten()
                .find(|one| one["id"] == id)
                .cloned()
        };
        let notes_book = restored(notes, &links.notes_book);
        let habits_book = restored(habits, &links.habits_book);
        if !moved && notes_book.is_none() && habits_book.is_none() {
            return Ok(());
        }
        if let Some(book) = notes_book {
            let first = links.notes_book.is_empty();
            links.notes.retain(|id, link| {
                found(&notes["notes"], id)
                    .and_then(|note| Note::deserialize(note).ok())
                    .is_some_and(|note| {
                        first
                            || note.name == link.name && cut(&written(&note), LONGEST) == link.body
                    })
            });
            links.notes_book = book;
        }
        if let Some(book) = habits_book {
            let first = links.habits_book.is_empty();
            let today = habits["day"].as_i64().unwrap_or_default();
            links.habits.retain(|id, link| {
                found(&habits["habits"], id)
                    .and_then(|habit| Habit::deserialize(habit).ok())
                    .is_some_and(|habit| {
                        first
                            || habit.name == link.name
                                && habit.per_week == link.per_week
                                && (today - 6..=today)
                                    .zip(&habit.recent)
                                    .all(|(day, done)| *done == link.days.contains(&day))
                    })
            });
            links.habits_book = book;
        }
        self.save()
    }

    fn start_over_when_all_is_gone(&mut self, notes: &Value, habits: &Value) -> Result<(), String> {
        let lost = |known: Vec<&String>, here: &Value| {
            known.len() > 1
                && here.as_array().is_some_and(|here| {
                    known
                        .iter()
                        .all(|id| here.iter().all(|one| one["id"] != id.as_str()))
                })
        };
        let notes = lost(self.links.notes.keys().collect(), notes);
        let habits = lost(self.links.habits.keys().collect(), habits);
        if notes {
            self.links.notes.clear();
        }
        if habits {
            self.links.habits.clear();
        }
        if notes || habits { self.save() } else { Ok(()) }
    }

    fn save(&self) -> Result<(), String> {
        let draft = self.path.with_extension("tmp");
        serde_json::to_vec(&self.links)
            .map_err(std::io::Error::from)
            .and_then(|bytes| std::fs::write(&draft, bytes))
            .and_then(|()| std::fs::rename(&draft, &self.path))
            .map_err(|error| format!("links.json was not saved: {error}"))
    }

    fn note(&mut self, here: &str, link: Option<NoteLink>) -> Result<(), String> {
        match link {
            Some(link) => self.links.notes.insert(here.to_owned(), link),
            None => self.links.notes.remove(here),
        };
        self.save()
    }

    fn habit(&mut self, here: &str, link: Option<HabitLink>) -> Result<(), String> {
        match link {
            Some(link) => self.links.habits.insert(here.to_owned(), link),
            None => self.links.habits.remove(here),
        };
        self.save()
    }
}

pub fn run(kept: &Kept, nudged: &Receiver<()>) {
    loop {
        let on = kept.keeping();
        if on && let Some(strata) = Strata::of(&kept.slate) {
            let problem = match pass(&strata, &kept.slate) {
                Ok(0) => String::new(),
                Ok(long) => format!("Notes too long for Slate, kept only in Strata: {long}"),
                Err(why) => why,
            };
            if !problem.is_empty() {
                eprintln!("notes in Strata: {problem}");
            }
            *kept.problem.lock().unwrap() = problem;
        }
        let waited = if on {
            nudged.recv_timeout(EVERY)
        } else {
            nudged.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match waited {
            Ok(()) => while nudged.recv_timeout(QUIET).is_ok() {},
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn pass(strata: &Strata, slate: &Slate) -> Result<usize, String> {
    let mut book = Book::open(slate)?;
    let mut long = 0;
    let (kept, found) = (topic(slate, "notes")?, topic(slate, "habits")?);
    book.fit(strata, &kept, &found)?;
    book.start_over_when_all_is_gone(&kept["notes"], &found["habits"])?;
    if let Some(here) = kept["notes"].as_array() {
        long = notes(strata, slate, &mut book, here)?;
    }
    if let (Some(here), Some(today)) = (found["habits"].as_array(), found["day"].as_i64()) {
        habits(strata, slate, &mut book, today, here)?;
    }
    Ok(long)
}

fn topic(slate: &Slate, name: &str) -> Result<Value, String> {
    Ok(slate.read(&[name], false)?["values"][name].take())
}

fn untouched(slate: &Slate, name: &str, before: &Value) -> Result<bool, String> {
    Ok(topic(slate, name)?[name]
        .as_array()
        .is_some_and(|here| here.contains(before)))
}

fn missing<L: Linked>(links: &BTreeMap<String, L>, here: &[Value]) -> Vec<(String, String)> {
    links
        .iter()
        .filter(|(id, _)| !here.iter().any(|one| one["id"] == id.as_str()))
        .map(|(id, link)| (id.clone(), link.there().to_owned()))
        .collect()
}

fn fresh() -> String {
    format!("{:012x}", RandomState::new().hash_one(0) >> 16)
}

fn plain(text: &str) -> String {
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn written(note: &Note) -> String {
    plain(&if note.checklist {
        note.items
            .iter()
            .map(|item| format!("[{}] {}", if item.done { "x" } else { " " }, item.text))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        note.text.clone()
    })
}

fn line(text: &str) -> Option<(bool, &str)> {
    text.strip_prefix("[ ]")
        .map(|rest| (false, rest.trim()))
        .or_else(|| text.strip_prefix("[x]").map(|rest| (true, rest.trim())))
}

fn ticks(text: &str) -> Option<Vec<(bool, &str)>> {
    text.lines()
        .map(line)
        .collect::<Option<Vec<_>>>()
        .filter(|ticks| !ticks.is_empty())
}

fn fits(text: &str) -> bool {
    match ticks(text) {
        Some(ticks) => {
            ticks.len() <= ITEMS && ticks.iter().all(|(_, text)| text.chars().count() <= LINE)
        }
        None => text.chars().count() <= PAGE,
    }
}

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn put(
    slate: &Slate,
    before: &Note,
    exists: bool,
    name: &str,
    text: Option<&str>,
) -> Result<String, String> {
    let ticks = text.and_then(ticks);
    let checklist = text.map_or(before.checklist, |_| ticks.is_some());
    if exists && checklist != before.checklist {
        slate.act(&json!({"act": "pad.note.remove", "id": before.id}))?;
    }
    let mut save = json!({"act": "pad.note.save", "id": before.id, "name": name,
        "checklist": checklist, "daily": before.daily});
    if let Some(text) = text.filter(|_| !checklist) {
        save["text"] = text.into();
    }
    slate.act(&save)?;
    let Some(ticks) = ticks else {
        return Ok(match text {
            Some(text) => text.to_owned(),
            None => written(before),
        });
    };
    let wanted = ticks
        .into_iter()
        .filter(|(_, text)| !text.is_empty())
        .collect::<Vec<_>>();
    let mut old = if before.checklist {
        before.items.clone()
    } else {
        Vec::new()
    };
    let same = old
        .iter()
        .zip(&wanted)
        .take_while(|(item, (_, text))| item.text == *text)
        .count();
    for (item, (done, _)) in old.iter().zip(&wanted).take(same) {
        if item.done != *done {
            slate.act(&json!({"act": "pad.note.item.set", "id": before.id, "item": item.id, "done": done}))?;
        }
    }
    let mut removed = old.split_off(same);
    for item in &removed {
        slate.act(&json!({"act": "pad.note.item.remove", "id": before.id, "item": item.id}))?;
    }
    for (done, text) in &wanted[same..] {
        let item = removed
            .iter()
            .position(|item| item.text == *text)
            .map_or_else(fresh, |at| removed.remove(at).id);
        slate.act(
            &json!({"act": "pad.note.item.add", "id": before.id, "item": item, "text": text}),
        )?;
        if *done {
            slate.act(
                &json!({"act": "pad.note.item.set", "id": before.id, "item": item, "done": true}),
            )?;
        }
    }
    Ok(plain(
        &wanted
            .iter()
            .map(|(done, text)| format!("[{}] {text}", if *done { "x" } else { " " }))
            .collect::<Vec<_>>()
            .join("\n"),
    ))
}

fn id_of(found: &Value) -> Result<String, String> {
    found["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Strata answered without an id".to_owned())
}

fn content(strata: &Strata, id: &str) -> Result<String, String> {
    let content = strata.send("GET", &format!("notes/{id}/content"), None)?;
    Ok(plain(
        content["text"].as_str().ok_or("Strata sent no text")?,
    ))
}

fn remove_there(strata: &Strata, method: &str, path: &str) -> Result<(), String> {
    match strata.send(method, path, None) {
        Err(refused) if refused.status != 404 => Err(refused.into()),
        _ => Ok(()),
    }
}

fn notes(strata: &Strata, slate: &Slate, book: &mut Book, here: &[Value]) -> Result<usize, String> {
    for (gone, there) in missing(&book.links.notes, here) {
        remove_there(strata, "POST", &format!("items/{there}/trash"))?;
        book.note(&gone, None)?;
    }
    let listed = strata.send("GET", "me/notes?kind=quick", None)?;
    let listed = listed.as_array().ok_or("Strata did not list its notes")?;
    let mut claimed = book
        .links
        .notes
        .values()
        .map(|link| link.id.clone())
        .collect::<BTreeSet<_>>();
    let mut long = 0;
    for value in here {
        let note = Note::deserialize(value).map_err(|error| error.to_string())?;
        let (title, body) = (note.name.clone(), cut(&written(&note), LONGEST));
        let Some(link) = book.links.notes.get(&note.id).cloned() else {
            let mut same = None;
            for found in listed
                .iter()
                .filter(|found| found["title"] == title.as_str())
            {
                let id = id_of(found)?;
                if !claimed.contains(&id) && content(strata, &id)? == body {
                    same = Some(id);
                    break;
                }
            }
            let (id, text) = match same {
                Some(id) => (id, body.clone()),
                None => {
                    let text = cut(&body, 10_000);
                    let made = strata.send(
                        "POST",
                        "me/notes",
                        Some(&json!({"quick": true, "title": title, "text": text})),
                    )?;
                    (id_of(&made)?, text)
                }
            };
            claimed.insert(id.clone());
            book.note(
                &note.id,
                Some(NoteLink {
                    id,
                    title: title.clone(),
                    text,
                    name: title,
                    body,
                    brought: false,
                }),
            )?;
            continue;
        };
        let there = match listed.iter().find(|found| found["id"] == link.id.as_str()) {
            Some(found) => Some(found.clone()),
            None => match strata.send("GET", &format!("notes/{}", link.id), None) {
                Ok(found) => found["trashedAt"].is_null().then_some(found),
                Err(refused) if refused.status == 404 => None,
                Err(refused) => return Err(refused.into()),
            },
        };
        let (renamed, rewritten) = (title != link.name, body != link.body);
        let changed = renamed || rewritten;
        let Some(there) = there else {
            if changed {
                book.note(&note.id, None)?;
            } else if link.brought && untouched(slate, "notes", value)? {
                slate.act(&json!({"act": "pad.note.remove", "id": note.id}))?;
                book.note(&note.id, None)?;
            }
            continue;
        };
        let theirs = content(strata, &link.id)?;
        let named = there["title"].as_str().unwrap_or_default().to_owned();
        let both_wrote = rewritten && theirs != link.text && theirs != body;
        let both_named = renamed && named != link.title && named != title;
        if both_wrote || both_named {
            book.note(&note.id, None)?;
            continue;
        }
        let seen = if changed {
            if rewritten && theirs != body {
                strata.send(
                    "PUT",
                    &format!("notes/{}/content", link.id),
                    Some(&json!({"text": body})),
                )?;
            }
            if renamed && named != title {
                strata.send(
                    "PATCH",
                    &format!("notes/{}", link.id),
                    Some(&json!({"title": title})),
                )?;
            }
            NoteLink {
                title: if renamed {
                    title.clone()
                } else {
                    link.title.clone()
                },
                text: if rewritten {
                    body.clone()
                } else {
                    link.text.clone()
                },
                name: title,
                body,
                ..link
            }
        } else if theirs != link.text || named != link.title {
            if !fits(&theirs) {
                long += 1;
                continue;
            }
            if !untouched(slate, "notes", value)? {
                continue;
            }
            let name = if named == link.title {
                title
            } else {
                cut(&named, NAME)
            };
            let text = (theirs != link.text).then_some(theirs.as_str());
            if text.is_some_and(|text| ticks(text).is_some() != note.checklist) {
                book.note(&note.id, None)?;
            }
            let body = put(slate, &note, true, &name, text)?;
            NoteLink {
                title: named,
                text: theirs,
                name,
                body,
                ..link
            }
        } else {
            continue;
        };
        book.note(&note.id, Some(seen))?;
    }
    for found in listed {
        let id = id_of(found)?;
        if claimed.contains(&id) {
            continue;
        }
        let text = content(strata, &id)?;
        if !fits(&text) {
            long += 1;
            continue;
        }
        let title = found["title"].as_str().unwrap_or_default().to_owned();
        let name = cut(&title, NAME);
        let note = Note {
            id: fresh(),
            ..Note::default()
        };
        let body = put(slate, &note, false, &name, Some(&text))?;
        book.note(
            &note.id,
            Some(NoteLink {
                id,
                title,
                text,
                name,
                body,
                brought: true,
            }),
        )?;
    }
    Ok(long)
}

fn habits(
    strata: &Strata,
    slate: &Slate,
    book: &mut Book,
    today: i64,
    here: &[Value],
) -> Result<(), String> {
    for (gone, there) in missing(&book.links.habits, here) {
        remove_there(strata, "DELETE", &format!("habits/{there}"))?;
        book.habit(&gone, None)?;
    }
    let listed = strata.send("GET", "me/habits", None)?;
    let listed = listed.as_array().ok_or("Strata did not list its habits")?;
    let week = today - 6..=today;
    let recent = |found: &Value| {
        found["recent"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|day| day_of(day.as_str()?))
            .collect::<BTreeSet<_>>()
    };
    let per_week_of = |found: &Value| found["perWeek"].as_i64().unwrap_or(7).clamp(1, 7);
    let mut claimed = book
        .links
        .habits
        .values()
        .map(|link| link.id.clone())
        .collect::<BTreeSet<_>>();
    for value in here {
        let habit = Habit::deserialize(value).map_err(|error| error.to_string())?;
        let done_here = week
            .clone()
            .zip(&habit.recent)
            .filter_map(|(day, done)| done.then_some(day))
            .collect::<BTreeSet<_>>();
        let name = cut(habit.name.trim(), NAME);
        let link = book.links.habits.get(&habit.id).cloned();
        let there = match &link {
            Some(link) => listed.iter().find(|found| found["id"] == link.id.as_str()),
            None => listed.iter().find(|found| {
                found["name"] == name.as_str()
                    && found["id"].as_str().is_some_and(|id| !claimed.contains(id))
            }),
        };
        let link = match (link, there) {
            (Some(link), None) => {
                let unchanged = name == link.name
                    && habit.per_week == link.per_week
                    && week
                        .clone()
                        .all(|day| done_here.contains(&day) == link.days.contains(&day));
                if !unchanged {
                    book.habit(&habit.id, None)?;
                } else if link.brought && untouched(slate, "habits", value)? {
                    slate.act(&json!({"act": "pad.habit.remove", "id": habit.id}))?;
                    book.habit(&habit.id, None)?;
                }
                continue;
            }
            (Some(link), Some(_)) => link,
            (None, Some(found)) => HabitLink {
                id: id_of(found)?,
                name: name.clone(),
                per_week: habit.per_week,
                ..HabitLink::default()
            },
            (None, None) => HabitLink {
                id: id_of(&strata.send(
                    "POST",
                    "me/habits",
                    Some(&json!({"name": name, "perWeek": habit.per_week})),
                )?)?,
                name: name.clone(),
                per_week: habit.per_week,
                ..HabitLink::default()
            },
        };
        claimed.insert(link.id.clone());
        let theirs = there.map(recent).unwrap_or_default();
        let free = untouched(slate, "habits", value)?;
        let (mut name_now, mut per_week) = (name.clone(), habit.per_week);
        if name != link.name || per_week != link.per_week {
            strata.send(
                "PATCH",
                &format!("habits/{}", link.id),
                Some(&json!({"name": name, "perWeek": per_week})),
            )?;
        } else if let Some(found) = there.filter(|_| free) {
            name_now = cut(found["name"].as_str().unwrap_or(&name), NAME);
            per_week = per_week_of(found);
            if name_now != name || per_week != habit.per_week {
                slate.act(&json!({"act": "pad.habit.save", "id": habit.id, "name": name_now, "perWeek": per_week}))?;
            }
        }
        let mut agreed = BTreeSet::new();
        for day in week.clone() {
            let (ticked, seen) = (done_here.contains(&day), link.days.contains(&day));
            let mut done = ticked;
            if ticked != seen {
                if day >= today - 1 && ticked != theirs.contains(&day) {
                    strata.send(
                        if ticked { "PUT" } else { "DELETE" },
                        &format!("habits/{}/check-ins/{}", link.id, date(day)),
                        None,
                    )?;
                }
            } else if free && day >= today - 1 && ticked != theirs.contains(&day) {
                done = !ticked;
                slate.act(
                    &json!({"act": "pad.habit.check", "id": habit.id, "day": day, "done": done}),
                )?;
            }
            if done {
                agreed.insert(day);
            }
        }
        book.habit(
            &habit.id,
            Some(HabitLink {
                name: name_now,
                per_week,
                days: agreed,
                ..link
            }),
        )?;
    }
    for found in listed {
        let id = id_of(found)?;
        if claimed.contains(&id) {
            continue;
        }
        let name = cut(found["name"].as_str().unwrap_or_default().trim(), NAME);
        let per_week = per_week_of(found);
        let here = fresh();
        slate.act(
            &json!({"act": "pad.habit.save", "id": here, "name": name, "perWeek": per_week}),
        )?;
        let theirs = recent(found);
        let mut days = BTreeSet::new();
        for day in [today - 1, today] {
            if theirs.contains(&day) {
                slate.act(
                    &json!({"act": "pad.habit.check", "id": here, "day": day, "done": true}),
                )?;
                days.insert(day);
            }
        }
        book.habit(
            &here,
            Some(HabitLink {
                id,
                name,
                per_week,
                days,
                brought: true,
            }),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{self, Pad, ok};

    const TODAY: i64 = 20_809;

    struct Folder(Pad);

    impl Folder {
        fn new() -> Self {
            let folder = std::env::temp_dir().join(format!("slate-strata-{}", fresh()));
            std::fs::create_dir_all(&folder).unwrap();
            let pad = Pad::new(json!({"folder": folder}));
            pad.held.lock().unwrap().today = TODAY;
            Self(pad)
        }

        fn sync(&self, address: &str) -> Result<usize, String> {
            pass(
                &Strata::at(address, "strata_pat_test".to_owned()),
                &self.0.slate,
            )
        }

        fn links(&self) -> Links {
            Book::open(&self.0.slate).unwrap().links
        }

        fn link(&self, notes: &[(&str, NoteLink)]) {
            let mut book = Book::open(&self.0.slate).unwrap();
            for (here, link) in notes {
                book.note(here, Some(link.clone())).unwrap();
            }
        }

        fn held(&self) -> std::sync::MutexGuard<'_, fake::Held> {
            self.0.held.lock().unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0.slate.folder);
        }
    }

    fn note(id: &str, name: &str, text: &str) -> Value {
        json!({"id": id, "name": name, "text": text, "checklist": false, "items": [], "daily": false})
    }

    fn linked(id: &str, text: &str, brought: bool) -> NoteLink {
        NoteLink {
            id: id.to_owned(),
            text: text.to_owned(),
            body: text.to_owned(),
            brought,
            ..NoteLink::default()
        }
    }

    fn habit(id: &str, name: &str, today: bool) -> Value {
        json!({"id": id, "name": name, "perWeek": 7, "recent": [false, false, false, false, false, false, today]})
    }

    fn none_written(heard: &fake::Heard) -> bool {
        !heard
            .lock()
            .unwrap()
            .iter()
            .any(|asked| !asked.starts_with("GET"))
    }

    #[test]
    fn both_sides_end_up_with_every_note_and_habit() {
        let folder = Folder::new();
        folder.held().notes.push(note("n", "Here", "one"));
        folder.held().habits.push(habit("h", "Walk", true));
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"r1","title":"There"}]"#),
            ok(r#"{"id":"r2"}"#),
            ok(r#"{"text":"[x] milk\n[ ] tea"}"#),
            ok(&format!(
                r#"[{{"id":"g1","name":"Read","perWeek":3,"recent":["{}"]}}]"#,
                date(TODAY - 1)
            )),
            ok(r#"{"id":"g2"}"#),
            ok("{}"),
        ]);
        folder.sync(&address).unwrap();
        let links = folder.links();
        let held = folder.held();
        assert_eq!(held.notes.len(), 2);
        assert_eq!(links.notes["n"].id, "r2");
        assert_eq!(held.notes[1]["checklist"], true);
        assert_eq!(held.notes[1]["items"][0]["done"], true);
        assert_eq!(held.habits[1]["perWeek"], 3);
        assert_eq!(held.habits[1]["recent"][5], true);
        assert_eq!(links.habits["h"].id, "g2");
        let asked = heard.lock().unwrap();
        assert!(asked[1].starts_with("POST /api/v1/me/notes "));
        assert!(asked[5].starts_with(&format!("PUT /api/v1/habits/g2/check-ins/{} ", date(TODAY))));
    }

    #[test]
    fn a_note_removed_there_stays_here_when_it_was_edited_here_or_made_here() {
        let folder = Folder::new();
        folder.held().notes = vec![
            note("a", "", "old"),
            note("b", "", "new"),
            note("c", "", "old"),
        ];
        folder.link(&[
            ("a", linked("ra", "old", true)),
            ("b", linked("rb", "old", true)),
            ("c", linked("rc", "old", false)),
        ]);
        let gone = || (404, "", "{}".to_owned());
        let (address, heard) = fake::server(vec![ok("[]"), gone(), gone(), gone(), ok("[]")]);
        folder.sync(&address).unwrap();
        let ids = folder
            .held()
            .notes
            .iter()
            .map(|note| note["id"].clone())
            .collect::<Vec<_>>();
        assert_eq!(ids, ["b", "c"]);
        assert!(!folder.links().notes.contains_key("b"));
        assert_eq!(folder.links().notes["c"].id, "rc");
        assert!(none_written(&heard));
    }

    #[test]
    fn a_note_removed_here_goes_to_the_trash_there() {
        let folder = Folder::new();
        folder.held().notes.push(note("b", "", "new"));
        folder.link(&[
            ("a", linked("ra", "old", false)),
            ("b", linked("rb", "new", false)),
        ]);
        let (address, heard) = fake::server(vec![
            ok("{}"),
            ok(r#"[{"id":"rb","title":""}]"#),
            ok(r#"{"text":"new"}"#),
            ok("[]"),
        ]);
        folder.sync(&address).unwrap();
        assert!(heard.lock().unwrap()[0].starts_with("POST /api/v1/items/ra/trash "));
        assert!(!folder.links().notes.contains_key("a"));
    }

    #[test]
    fn a_pad_that_lost_everything_gets_it_back_and_trashes_nothing() {
        let folder = Folder::new();
        folder.link(&[
            ("a", linked("ra", "one", false)),
            ("b", linked("rb", "two", false)),
        ]);
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"ra","title":""},{"id":"rb","title":""}]"#),
            ok(r#"{"text":"one"}"#),
            ok(r#"{"text":"two"}"#),
            ok("[]"),
        ]);
        folder.sync(&address).unwrap();
        assert_eq!(folder.held().notes.len(), 2);
        assert!(none_written(&heard));
    }

    #[test]
    fn what_a_restored_book_misses_is_not_removed_there() {
        let folder = Folder::new();
        folder.held().book = Some("first");
        folder.held().habits = vec![habit("h", "Read", false)];
        let read = r#"[{"id":"rh","name":"Read","perWeek":7,"recent":[]}]"#;
        let (address, _) = fake::server(vec![ok("[]"), ok(read)]);
        folder.sync(&address).unwrap();
        assert_eq!(folder.links().habits["h"].id, "rh");
        folder.held().book = Some("restored");
        folder.held().habits.clear();
        let mut book = Book::open(&folder.0.slate).unwrap();
        book.links.account.clear();
        book.save().unwrap();
        let (address, heard) = fake::server(vec![ok("[]"), ok(read)]);
        folder.sync(&address).unwrap();
        assert!(none_written(&heard));
        assert_eq!(folder.held().habits[0]["name"], "Read");
    }

    #[test]
    fn links_to_another_account_are_left_behind() {
        let folder = Folder::new();
        folder.held().notes = vec![note("a", "", "one")];
        folder.link(&[
            ("a", linked("ra", "one", true)),
            ("b", linked("rb", "two", true)),
        ]);
        let mut book = Book::open(&folder.0.slate).unwrap();
        book.links.account = "another".to_owned();
        book.save().unwrap();
        let (address, heard) =
            fake::server(vec![ok("[]"), ok("[]"), ok(r#"{"id":"new"}"#), ok("[]")]);
        folder.sync(&address).unwrap();
        assert!(heard.lock().unwrap()[2].starts_with("POST /api/v1/me/notes "));
        assert_eq!(folder.links().notes["a"].id, "new");
        assert_eq!(folder.held().notes.len(), 1);
    }

    #[test]
    fn a_new_token_for_the_same_account_keeps_the_links() {
        let folder = Folder::new();
        folder.held().notes = vec![note("a", "", "edited")];
        folder.link(&[("a", linked("ra", "one", false))]);
        let mut book = Book::open(&folder.0.slate).unwrap();
        book.links.account = "the old token".to_owned();
        book.save().unwrap();
        let listed = || ok(r#"[{"id":"ra","title":""}]"#);
        let (address, heard) = fake::server(vec![
            listed(),
            listed(),
            ok(r#"{"text":"one"}"#),
            ok("{}"),
            ok("[]"),
        ]);
        folder.sync(&address).unwrap();
        assert!(heard.lock().unwrap()[3].starts_with("PUT /api/v1/notes/ra/content "));
        assert_eq!(folder.held().notes.len(), 1);
    }

    #[test]
    fn a_note_deleted_there_while_the_token_was_out_of_date_is_not_made_again() {
        let folder = Folder::new();
        folder.held().notes = vec![note("a", "", "one"), note("b", "", "two")];
        folder.link(&[
            ("a", linked("ra", "one", true)),
            ("b", linked("rb", "two", true)),
        ]);
        let mut book = Book::open(&folder.0.slate).unwrap();
        book.links.account = "the old token".to_owned();
        book.save().unwrap();
        let listed = || ok(r#"[{"id":"ra","title":""}]"#);
        let (address, heard) = fake::server(vec![
            listed(),
            listed(),
            ok(r#"{"text":"one"}"#),
            (404, "", "{}".to_owned()),
            ok("[]"),
        ]);
        folder.sync(&address).unwrap();
        assert!(none_written(&heard));
        assert_eq!(folder.held().notes.len(), 1);
    }

    #[test]
    fn links_of_notes_wait_while_notes_are_switched_off() {
        let folder = Folder::new();
        folder.link(&[("a", linked("ra", "one", false))]);
        let mut book = Book::open(&folder.0.slate).unwrap();
        (book.links.notes_book, book.links.habits_book) = Default::default();
        let (address, _) = fake::server(vec![]);
        let strata = Strata::at(&address, "strata_pat_test".to_owned());
        book.links.account = strata.account();
        book.fit(
            &strata,
            &Value::Null,
            &json!({"book": "one", "habits": [], "day": 1}),
        )
        .unwrap();
        assert_eq!(book.links.notes["a"].id, "ra");
        assert_eq!(book.links.habits_book, "one");
    }

    #[test]
    fn a_goal_from_a_backup_does_not_replace_the_newer_one_there() {
        let folder = Folder::new();
        folder.held().habits = vec![json!({"id": "h", "name": "Read", "perWeek": 3, "recent": []})];
        let (address, heard) = fake::server(vec![
            ok("[]"),
            ok(r#"[{"id":"rh","name":"Read","perWeek":5,"recent":[]}]"#),
        ]);
        folder.sync(&address).unwrap();
        assert!(none_written(&heard));
        assert_eq!(folder.held().habits[0]["perWeek"], 5);
    }

    #[test]
    fn an_older_note_from_a_backup_does_not_replace_the_newer_one_there() {
        let folder = Folder::new();
        folder.held().book = Some("restored");
        folder.held().notes = vec![note("a", "", "older")];
        folder.link(&[("a", linked("ra", "newer", false))]);
        let mut book = Book::open(&folder.0.slate).unwrap();
        book.links.notes_book = "first".to_owned();
        book.save().unwrap();
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"ra","title":""}]"#),
            ok(r#"{"text":"newer"}"#),
            ok(r#"{"id":"new"}"#),
            ok(r#"{"text":"newer"}"#),
            ok("[]"),
        ]);
        folder.sync(&address).unwrap();
        assert!(
            heard
                .lock()
                .unwrap()
                .iter()
                .all(|asked| !asked.starts_with("PUT"))
        );
        let held = folder.held();
        assert_eq!(held.notes[0]["text"], "older");
        assert_eq!(held.notes[1]["text"], "newer");
    }

    #[test]
    fn a_note_renamed_on_both_sides_keeps_both_names() {
        let folder = Folder::new();
        folder.held().notes = vec![note("a", "Here", "one")];
        folder.link(&[("a", linked("ra", "one", false))]);
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"ra","title":"There"}]"#),
            ok(r#"{"text":"one"}"#),
            ok("[]"),
        ]);
        folder.sync(&address).unwrap();
        assert!(none_written(&heard));
        assert!(!folder.links().notes.contains_key("a"));
    }

    #[test]
    fn a_note_too_long_for_slate_stays_in_strata_uncut() {
        let folder = Folder::new();
        let content = ok(&json!({"text": "word ".repeat(2_400)}).to_string());
        let listed = || ok(r#"[{"id":"r","title":"Long"}]"#);
        let (address, heard) = fake::server(vec![
            listed(),
            content.clone(),
            ok("[]"),
            listed(),
            content,
            ok("[]"),
        ]);
        assert_eq!(folder.sync(&address), Ok(1));
        assert_eq!(folder.sync(&address), Ok(1));
        assert!(folder.held().notes.is_empty());
        assert!(none_written(&heard));
    }

    #[test]
    fn a_note_changed_on_both_sides_keeps_both() {
        let folder = Folder::new();
        folder.held().notes.push(note("n", "", "mine"));
        folder.link(&[("n", linked("r", "old", false))]);
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"r","title":""}]"#),
            ok(r#"{"text":"theirs"}"#),
            ok("[]"),
        ]);
        folder.sync(&address).unwrap();
        assert_eq!(folder.held().notes[0]["text"], "mine");
        assert!(folder.links().notes.is_empty());
        assert!(none_written(&heard));
    }

    #[test]
    fn a_change_there_reaches_the_list_here_and_keeps_item_ids() {
        let folder = Folder::new();
        folder.held().notes.push(json!({"id": "n", "name": "Shop", "text": "", "checklist": true, "daily": true,
            "items": [{"id": "1", "text": "milk", "done": false}, {"id": "2", "text": "tea", "done": false}]}));
        let mut link = linked("r", "[ ] milk\n[ ] tea", true);
        (link.title, link.name) = ("Shop".to_owned(), "Shop".to_owned());
        folder.link(&[("n", link)]);
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"r","title":"Shop"}]"#),
            ok(r#"{"text":"[x] milk\n[ ] eggs\n[ ] tea"}"#),
            ok("[]"),
        ]);
        folder.sync(&address).unwrap();
        let items = folder.held().notes[0]["items"].clone();
        assert_eq!(items[0], json!({"id": "1", "text": "milk", "done": true}));
        assert_eq!(items[1]["text"], "eggs");
        assert_eq!(items[2], json!({"id": "2", "text": "tea", "done": false}));
        assert!(none_written(&heard));
    }

    #[test]
    fn a_note_already_there_is_not_posted_again_when_the_links_are_lost() {
        let folder = Folder::new();
        folder.held().notes.push(note("n", "Same", "text"));
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"r","title":"Same"}]"#),
            ok(r#"{"text":"text"}"#),
            ok("[]"),
        ]);
        folder.sync(&address).unwrap();
        assert_eq!(folder.links().notes["n"].id, "r");
        assert_eq!(folder.held().notes.len(), 1);
        assert!(none_written(&heard));
    }

    #[test]
    fn a_refusal_changes_nothing() {
        let folder = Folder::new();
        folder.link(&[("a", linked("r", "old", false))]);
        let (address, _) = fake::server(vec![(403, "", "{}".to_owned())]);
        assert!(folder.sync(&address).unwrap_err().contains("can only read"));
        assert_eq!(folder.links().notes["a"].id, "r");
        assert!(folder.held().done.is_empty());
    }

    #[test]
    fn nothing_is_asked_of_strata_while_notes_and_habits_are_off_in_slate() {
        let folder = Folder::new();
        folder.link(&[("a", linked("r", "old", false))]);
        folder.held().off = true;
        assert_eq!(folder.sync("http://127.0.0.1:9"), Ok(0));
        assert_eq!(folder.links().notes.len(), 1);
    }
}
