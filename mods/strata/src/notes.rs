use crate::Kept;
use crate::calendar::Strata;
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

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Links {
    account: String,
    notes_book: String,
    notes: BTreeMap<String, NoteLink>,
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

    fn fit(&mut self, strata: &Strata, notes: &Value) -> Result<(), String> {
        let links = &mut self.links;
        let account = strata.account();
        let moved = links.account != account;
        if moved && !links.account.is_empty() && !links.notes.is_empty() {
            let there = strata
                .send("GET", "me/notes?kind=quick", None)?
                .as_array()
                .into_iter()
                .flatten()
                .map(id_of)
                .collect::<Result<BTreeSet<_>, _>>()?;
            if !links.notes.values().any(|link| there.contains(&link.id)) {
                links.notes.clear();
            }
        }
        links.account = account;
        let restored = notes["book"]
            .as_str()
            .filter(|book| *book != links.notes_book);
        if !moved && restored.is_none() {
            return Ok(());
        }
        if let Some(book) = restored {
            let first = links.notes_book.is_empty();
            links.notes.retain(|id, link| {
                notes["notes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|one| one["id"] == id.as_str())
                    .and_then(|note| Note::deserialize(note).ok())
                    .is_some_and(|note| {
                        first
                            || note.name == link.name && cut(&written(&note), LONGEST) == link.body
                    })
            });
            links.notes_book = book.to_owned();
        }
        self.save()
    }

    fn start_over_when_all_is_gone(&mut self, here: &Value) -> Result<(), String> {
        let known = &mut self.links.notes;
        if known.len() < 2
            || here.as_array().is_none_or(|here| {
                here.iter()
                    .any(|one| one["id"].as_str().is_some_and(|id| known.contains_key(id)))
            })
        {
            return Ok(());
        }
        known.clear();
        self.save()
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
}

pub fn run(kept: &Kept, nudged: &Receiver<()>) {
    loop {
        let on = kept.keeping();
        if on && let Some(strata) = Strata::of(&kept.slate) {
            let problem = match pass(&strata, &kept.slate) {
                Ok(0) => String::new(),
                Ok(long) => {
                    format!("Notes exceed Slate’s length limit and stay in Strata only: {long}")
                }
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
    let kept = topic(slate)?;
    book.fit(strata, &kept)?;
    book.start_over_when_all_is_gone(&kept["notes"])?;
    kept["notes"]
        .as_array()
        .map_or(Ok(0), |here| notes(strata, slate, &mut book, here))
}

fn topic(slate: &Slate) -> Result<Value, String> {
    Ok(slate.read(&["notes"], false)?["values"]["notes"].take())
}

fn untouched(slate: &Slate, before: &Value) -> Result<bool, String> {
    Ok(topic(slate)?["notes"]
        .as_array()
        .is_some_and(|here| here.contains(before)))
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

fn notes(strata: &Strata, slate: &Slate, book: &mut Book, here: &[Value]) -> Result<usize, String> {
    let gone = book
        .links
        .notes
        .iter()
        .filter(|(id, _)| !here.iter().any(|one| one["id"] == id.as_str()))
        .map(|(id, link)| (id.clone(), link.id.clone()))
        .collect::<Vec<_>>();
    for (gone, there) in gone {
        match strata.send("POST", &format!("items/{there}/trash"), None) {
            Err(refused) if refused.status != 404 => return Err(refused.into()),
            _ => book.note(&gone, None)?,
        }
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
            } else if link.brought && untouched(slate, value)? {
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
            if !untouched(slate, value)? {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{self, Pad, ok};

    struct Folder(Pad);

    impl Folder {
        fn new() -> Self {
            let folder = std::env::temp_dir().join(format!("slate-strata-{}", fresh()));
            std::fs::create_dir_all(&folder).unwrap();
            let pad = Pad::new(json!({"folder": folder}));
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

    fn none_written(heard: &fake::Heard) -> bool {
        !heard
            .lock()
            .unwrap()
            .iter()
            .any(|asked| !asked.starts_with("GET"))
    }

    #[test]
    fn both_sides_end_up_with_every_note() {
        let folder = Folder::new();
        folder.held().notes.push(note("n", "Here", "one"));
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"r1","title":"There"}]"#),
            ok(r#"{"id":"r2"}"#),
            ok(r#"{"text":"[x] milk\n[ ] tea"}"#),
        ]);
        folder.sync(&address).unwrap();
        let links = folder.links();
        let held = folder.held();
        assert_eq!(held.notes.len(), 2);
        assert_eq!(links.notes["n"].id, "r2");
        assert_eq!(held.notes[1]["checklist"], true);
        assert_eq!(held.notes[1]["items"][0]["done"], true);
        let asked = heard.lock().unwrap();
        assert!(asked[1].starts_with("POST /api/v1/me/notes "));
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
        let (address, heard) = fake::server(vec![ok("[]"), gone(), gone(), gone()]);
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
        ]);
        folder.sync(&address).unwrap();
        assert_eq!(folder.held().notes.len(), 2);
        assert!(none_written(&heard));
    }

    #[test]
    fn what_a_restored_book_misses_is_not_removed_there() {
        let folder = Folder::new();
        folder.held().book = Some("first");
        folder.held().notes = vec![note("n", "Read", "one")];
        let there = || {
            vec![
                ok(r#"[{"id":"rn","title":"Read"}]"#),
                ok(r#"{"text":"one"}"#),
            ]
        };
        let (address, _) = fake::server(there());
        folder.sync(&address).unwrap();
        assert_eq!(folder.links().notes["n"].id, "rn");
        folder.held().book = Some("restored");
        folder.held().notes.clear();
        let mut book = Book::open(&folder.0.slate).unwrap();
        book.links.account.clear();
        book.save().unwrap();
        let (address, heard) = fake::server(there());
        folder.sync(&address).unwrap();
        assert!(none_written(&heard));
        assert_eq!(folder.held().notes[0]["name"], "Read");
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
        let (address, heard) = fake::server(vec![ok("[]"), ok("[]"), ok(r#"{"id":"new"}"#)]);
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
        let (address, heard) =
            fake::server(vec![listed(), listed(), ok(r#"{"text":"one"}"#), ok("{}")]);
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
        let (address, _) = fake::server(vec![]);
        let strata = Strata::at(&address, "strata_pat_test".to_owned());
        book.fit(&strata, &Value::Null).unwrap();
        assert_eq!(book.links.notes["a"].id, "ra");
        assert_eq!(book.links.account, strata.account());
    }

    #[test]
    fn links_from_when_habits_were_kept_too_still_load() {
        let folder = Folder::new();
        std::fs::write(
            folder.0.slate.folder.join("links.json"),
            r#"{"account":"x","notes_book":"b","habits_book":"b","notes":{"a":{"id":"ra"}},"habits":{"h":{"id":"rh","name":"Read","perWeek":3,"days":[20809],"brought":true}}}"#,
        )
        .unwrap();
        assert_eq!(folder.links().notes["a"].id, "ra");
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
        let (address, heard) = fake::server(vec![listed(), content.clone(), listed(), content]);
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
        assert!(
            folder
                .sync(&address)
                .unwrap_err()
                .contains("Read-only Strata token")
        );
        assert_eq!(folder.links().notes["a"].id, "r");
        assert!(folder.held().done.is_empty());
    }

    #[test]
    fn nothing_is_asked_of_strata_while_notes_are_off_in_slate() {
        let folder = Folder::new();
        folder.link(&[("a", linked("r", "old", false))]);
        folder.held().off = true;
        assert_eq!(folder.sync("http://127.0.0.1:9"), Ok(0));
        assert_eq!(folder.links().notes.len(), 1);
    }
}
