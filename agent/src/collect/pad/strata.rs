use super::Book;
use super::act::fresh;
use super::clock::Zone;
use super::state::{Habit, HabitLink, Item, Note, NoteLink, Pad};
use crate::collect::calendar::{self, strata::Strata};
use crate::collect::people::when::{date, day_of};
use crate::server::now_ms;
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(5 * 60);
const QUIET: Duration = Duration::from_secs(2);

type Change<'a> = &'a dyn Fn(&mut dyn FnMut(&mut Pad)) -> Result<(), String>;

pub fn run(book: &Book, synced: &Receiver<()>) {
    let mut asked = true;
    loop {
        let on = book.pad.lock().unwrap().strata;
        let shown = ["notes", "habits"]
            .iter()
            .any(|topic| book.hub.watched(topic));
        if on && (asked || shown) && book.kept_in_strata_allowed() {
            let done = match calendar::connection(&book.config) {
                Some(strata) => pass(
                    &strata,
                    Zone::Local.day(now_ms() as i64),
                    &|edit| {
                        book.change(|pad| {
                            edit(pad);
                            Ok(())
                        })
                    },
                    (book.config.allows("notes"), book.config.allows("habits")),
                ),
                None => Err(super::unconnected()),
            };
            let problem = done.err().unwrap_or_default();
            if !problem.is_empty() {
                crate::log::write(&format!("notes in Strata: {problem}"));
            }
            *book.problem.lock().unwrap() = problem;
            book.publish();
        }
        let waited = if on {
            synced.recv_timeout(EVERY)
        } else {
            synced.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        asked = match waited {
            Ok(()) => {
                while synced.recv_timeout(QUIET).is_ok() {}
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
    }
}

fn pass(
    strata: &Strata,
    today: i64,
    change: Change,
    (with_notes, with_habits): (bool, bool),
) -> Result<(), String> {
    let mut kept = Pad::default();
    change(&mut |pad| kept = pad.clone())?;
    if with_notes {
        notes(strata, today, &kept, change)?;
    }
    if with_habits {
        habits(strata, today, &kept, change)?;
    }
    Ok(())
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

fn read(note: &mut Note, text: String) {
    let ticks = text.lines().map(line).collect::<Option<Vec<_>>>();
    match ticks {
        Some(ticks) if !ticks.is_empty() => {
            let mut before = std::mem::take(&mut note.items);
            note.items = ticks
                .into_iter()
                .map(|(done, text)| Item {
                    id: before
                        .iter()
                        .position(|item| item.text == text)
                        .map_or_else(fresh, |at| before.remove(at).id),
                    text: text.to_owned(),
                    done,
                })
                .collect();
            note.checklist = true;
            note.text.clear();
        }
        _ => {
            note.checklist = false;
            note.items.clear();
            note.text = text;
        }
    }
}

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn id_of(found: &Value) -> Result<String, String> {
    found["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Strata answered without an id".to_owned())
}

fn remove_there(strata: &Strata, method: &str, path: &str) -> Result<(), String> {
    match strata.send(method, path, None) {
        Err(refused) if refused.status != 404 => Err(refused.into()),
        _ => Ok(()),
    }
}

fn notes(strata: &Strata, today: i64, kept: &Pad, change: Change) -> Result<(), String> {
    for gone in &kept.gone_notes {
        remove_there(strata, "POST", &format!("items/{gone}/trash"))?;
        change(&mut |pad| pad.gone_notes.retain(|id| id != gone))?;
    }
    let listed = strata.send("GET", "me/notes?kind=quick", None)?;
    let listed = listed.as_array().ok_or("Strata did not list its notes")?;
    for note in &kept.notes {
        let mut note = note.clone();
        note.turn(today);
        let (title, body) = (cut(&note.name, 200), cut(&written(&note), 100_000));
        let Some(link) = note.strata.clone() else {
            let body = cut(&body, 10_000);
            let id = id_of(&strata.send(
                "POST",
                "me/notes",
                Some(&json!({"quick": true, "title": title, "text": body})),
            )?)?;
            let link = NoteLink {
                id,
                title,
                text: body,
            };
            change(
                &mut |pad| match pad.notes.iter_mut().find(|known| known.id == note.id) {
                    Some(known) => known.strata = Some(link.clone()),
                    None => pad.gone_notes.push(link.id.clone()),
                },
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
        let changed = title != link.title || body != link.text;
        let unlink = |pad: &mut Pad| {
            if let Some(known) = pad.notes.iter_mut().find(|known| known.id == note.id) {
                known.strata = None;
            }
        };
        let Some(there) = there else {
            change(&mut |pad| {
                if changed {
                    unlink(pad);
                } else {
                    pad.notes.retain(|known| {
                        known.id != note.id || written(known) != body || known.name != note.name
                    });
                }
            })?;
            continue;
        };
        let content = strata.send("GET", &format!("notes/{}/content", link.id), None)?;
        let theirs = plain(content["text"].as_str().ok_or("Strata sent no text")?);
        let named = there["title"].as_str().unwrap_or_default().to_owned();
        if changed && theirs != link.text && theirs != body {
            change(&mut |pad| unlink(pad))?;
            continue;
        }
        let seen = if changed {
            if theirs != body {
                strata.send(
                    "PUT",
                    &format!("notes/{}/content", link.id),
                    Some(&json!({"text": body})),
                )?;
            }
            if named != title {
                strata.send(
                    "PATCH",
                    &format!("notes/{}", link.id),
                    Some(&json!({"title": title})),
                )?;
            }
            NoteLink {
                title,
                text: body.clone(),
                ..link
            }
        } else if theirs != body || named != title {
            NoteLink {
                title: named,
                text: theirs,
                ..link
            }
        } else {
            continue;
        };
        change(&mut |pad| {
            let Some(known) = pad.notes.iter_mut().find(|known| known.id == note.id) else {
                return;
            };
            known.turn(today);
            if !changed && written(known) == body && known.name == note.name {
                known.name.clone_from(&seen.title);
                read(known, seen.text.clone());
            }
            known.strata = Some(seen.clone());
        })?;
    }
    for found in listed {
        let id = id_of(found)?;
        if kept.gone_notes.contains(&id)
            || kept
                .notes
                .iter()
                .any(|note| note.strata.as_ref().is_some_and(|link| link.id == id))
        {
            continue;
        }
        let content = strata.send("GET", &format!("notes/{id}/content"), None)?;
        let text = plain(content["text"].as_str().ok_or("Strata sent no text")?);
        let title = found["title"].as_str().unwrap_or_default().to_owned();
        let mut note = Note {
            id: fresh(),
            name: title.clone(),
            day: today,
            strata: Some(NoteLink {
                id,
                title,
                text: text.clone(),
            }),
            ..Note::default()
        };
        read(&mut note, text);
        change(&mut |pad| pad.notes.push(note.clone()))?;
    }
    Ok(())
}

fn habits(strata: &Strata, today: i64, kept: &Pad, change: Change) -> Result<(), String> {
    for gone in &kept.gone_habits {
        remove_there(strata, "DELETE", &format!("habits/{gone}"))?;
        change(&mut |pad| pad.gone_habits.retain(|id| id != gone))?;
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
            .collect::<std::collections::BTreeSet<_>>()
    };
    let linked = |id: &str| {
        kept.gone_habits.iter().any(|gone| gone == id)
            || kept
                .habits
                .iter()
                .any(|habit| habit.strata.as_ref().is_some_and(|link| link.id == id))
    };
    let mut taken = Vec::new();
    for habit in &kept.habits {
        let name = cut(habit.name.trim(), 80);
        let there = match &habit.strata {
            Some(link) => listed.iter().find(|found| found["id"] == link.id.as_str()),
            None => listed.iter().find(|found| {
                found["name"] == name.as_str()
                    && found["id"]
                        .as_str()
                        .is_some_and(|id| !linked(id) && !taken.iter().any(|one| one == id))
            }),
        };
        let link = match (&habit.strata, there) {
            (Some(link), None) => {
                let unchanged = name == link.name
                    && habit.per_week == link.per_week
                    && week
                        .clone()
                        .all(|day| habit.days.contains(&day) == link.days.contains(&day));
                change(&mut |pad| {
                    if unchanged {
                        pad.habits.retain(|known| known != habit);
                    } else if let Some(known) =
                        pad.habits.iter_mut().find(|known| known.id == habit.id)
                    {
                        known.strata = None;
                    }
                })?;
                continue;
            }
            (Some(link), Some(_)) => link.clone(),
            (None, Some(found)) => HabitLink {
                id: id_of(found)?,
                name: name.clone(),
                per_week: found["perWeek"].as_i64().unwrap_or(7),
                days: recent(found),
            },
            (None, None) => HabitLink {
                id: id_of(&strata.send(
                    "POST",
                    "me/habits",
                    Some(&json!({"name": name, "perWeek": habit.per_week})),
                )?)?,
                name: name.clone(),
                per_week: habit.per_week,
                days: Default::default(),
            },
        };
        taken.push(link.id.clone());
        let theirs = there.map(&recent).unwrap_or_default();
        let (mut name_now, mut per_week) = (name.clone(), habit.per_week);
        if name != link.name || per_week != link.per_week {
            strata.send(
                "PATCH",
                &format!("habits/{}", link.id),
                Some(&json!({"name": name, "perWeek": per_week})),
            )?;
        } else if let Some(found) = there {
            name_now = found["name"].as_str().unwrap_or(&name).to_owned();
            per_week = found["perWeek"].as_i64().unwrap_or(per_week);
        }
        let mut days = habit.days.clone();
        let mut agreed = std::collections::BTreeSet::new();
        for day in week.clone() {
            let (here, seen) = (habit.days.contains(&day), link.days.contains(&day));
            let done = if here == seen {
                theirs.contains(&day)
            } else {
                if day >= today - 1 && here != theirs.contains(&day) {
                    strata.send(
                        if here { "PUT" } else { "DELETE" },
                        &format!("habits/{}/check-ins/{}", link.id, date(day)),
                        None,
                    )?;
                }
                here
            };
            if done {
                agreed.insert(day);
                days.insert(day);
            } else {
                days.remove(&day);
            }
        }
        let link = HabitLink {
            name: name_now.clone(),
            per_week,
            days: agreed,
            id: link.id,
        };
        change(
            &mut |pad| match pad.habits.iter_mut().find(|known| known.id == habit.id) {
                Some(known) => {
                    if known == habit {
                        known.name.clone_from(&name_now);
                        known.per_week = per_week;
                        known.days.clone_from(&days);
                    }
                    known.strata = Some(link.clone());
                }
                None => pad.gone_habits.push(link.id.clone()),
            },
        )?;
    }
    for found in listed {
        let id = id_of(found)?;
        if linked(&id) || taken.contains(&id) {
            continue;
        }
        let name = found["name"].as_str().unwrap_or_default().to_owned();
        let per_week = found["perWeek"].as_i64().unwrap_or(7);
        let habit = Habit {
            id: fresh(),
            name: name.clone(),
            per_week,
            days: recent(found),
            strata: Some(HabitLink {
                id,
                name,
                per_week,
                days: recent(found),
            }),
        };
        change(&mut |pad| pad.habits.push(habit.clone()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::people::rest::fake;
    use std::cell::RefCell;

    const TODAY: i64 = 20_809;

    fn sync(pad: &RefCell<Pad>, address: &str) -> Result<(), String> {
        pass(
            &Strata::at(address, "strata_pat_test".to_owned()),
            TODAY,
            &|edit| {
                edit(&mut pad.borrow_mut());
                Ok(())
            },
            (true, true),
        )
    }

    fn ok(body: &str) -> (u16, &'static str, String) {
        (200, "", body.to_owned())
    }

    #[test]
    fn both_sides_end_up_with_every_note_and_habit() {
        let pad = RefCell::new(Pad::default());
        pad.borrow_mut().notes.push(Note {
            id: "n".to_owned(),
            name: "Here".to_owned(),
            text: "one".to_owned(),
            ..Note::default()
        });
        pad.borrow_mut().habits.push(Habit {
            id: "h".to_owned(),
            name: "Walk".to_owned(),
            days: [TODAY].into(),
            ..Habit::default()
        });
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"r1","title":"There"}]"#),
            ok(r#"{"id":"r2"}"#),
            ok(r#"{"text":"[x] milk\n[ ] tea"}"#),
            ok(&format!(
                r#"[{{"id":"g1","name":"Read","perWeek":3,"recent":["{}"]}}]"#,
                date(TODAY - 3)
            )),
            ok(r#"{"id":"g2"}"#),
            ok("{}"),
        ]);
        sync(&pad, &address).unwrap();
        let pad = pad.into_inner();
        assert_eq!(pad.notes.len(), 2);
        assert_eq!(pad.notes[0].strata.as_ref().unwrap().id, "r2");
        assert!(pad.notes[1].checklist && pad.notes[1].items[0].done);
        assert_eq!(pad.habits[1].per_week, 3);
        assert!(pad.habits[1].days.contains(&(TODAY - 3)));
        assert_eq!(pad.habits[0].strata.as_ref().unwrap().id, "g2");
        let asked = heard.lock().unwrap();
        assert!(asked[1].starts_with("POST /api/v1/me/notes "));
        assert!(asked[5].starts_with(&format!("PUT /api/v1/habits/g2/check-ins/{} ", date(TODAY))));
    }

    #[test]
    fn a_note_removed_there_stays_here_when_it_was_edited_here() {
        let note = |id: &str, text: &str| Note {
            id: id.to_owned(),
            text: text.to_owned(),
            strata: Some(NoteLink {
                id: format!("r{id}"),
                title: String::new(),
                text: "old".to_owned(),
            }),
            ..Note::default()
        };
        let pad = RefCell::new(Pad::default());
        pad.borrow_mut().notes = vec![note("a", "old"), note("b", "new")];
        let (address, _) = fake::server(vec![
            ok("[]"),
            (404, "", "{}".to_owned()),
            (404, "", "{}".to_owned()),
            ok("[]"),
        ]);
        sync(&pad, &address).unwrap();
        let pad = pad.into_inner();
        assert_eq!(pad.notes.len(), 1);
        assert!(pad.notes[0].id == "b" && pad.notes[0].strata.is_none());
    }

    #[test]
    fn a_long_note_from_there_is_not_cut() {
        let pad = RefCell::new(Pad::default());
        let text = "word ".repeat(2_400);
        let content = ok(&json!({"text": text}).to_string());
        let listed = || ok(r#"[{"id":"r","title":"Long"}]"#);
        let (address, heard) = fake::server(vec![
            listed(),
            content.clone(),
            ok("[]"),
            listed(),
            content,
            ok("[]"),
        ]);
        sync(&pad, &address).unwrap();
        sync(&pad, &address).unwrap();
        assert_eq!(pad.into_inner().notes[0].text, text.trim());
        assert!(
            !heard
                .lock()
                .unwrap()
                .iter()
                .any(|asked| asked.starts_with("PUT"))
        );
    }

    #[test]
    fn a_note_changed_on_both_sides_keeps_both() {
        let pad = RefCell::new(Pad::default());
        pad.borrow_mut().notes.push(Note {
            id: "n".to_owned(),
            text: "mine".to_owned(),
            strata: Some(NoteLink {
                id: "r".to_owned(),
                title: String::new(),
                text: "old".to_owned(),
            }),
            ..Note::default()
        });
        let (address, heard) = fake::server(vec![
            ok(r#"[{"id":"r","title":""}]"#),
            ok(r#"{"text":"theirs"}"#),
            ok("[]"),
        ]);
        sync(&pad, &address).unwrap();
        let pad = pad.into_inner();
        assert_eq!(pad.notes[0].text, "mine");
        assert!(pad.notes[0].strata.is_none());
        assert!(
            !heard
                .lock()
                .unwrap()
                .iter()
                .any(|asked| asked.starts_with("PUT"))
        );
    }

    #[test]
    fn a_refusal_changes_nothing() {
        let pad = RefCell::new(Pad::default());
        pad.borrow_mut().gone_notes.push("r".to_owned());
        let (address, _) = fake::server(vec![(403, "", "{}".to_owned())]);
        assert!(sync(&pad, &address).unwrap_err().contains("can only read"));
        assert_eq!(pad.into_inner().gone_notes, ["r"]);
    }
}
