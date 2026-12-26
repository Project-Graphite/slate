use super::paths::tests::{given as made, live};
use super::*;
use crate::engine::skills::{Mind, Told};
use slate_mod::Slate;
use std::collections::BTreeSet;
use std::io::Write;
use std::sync::OnceLock;

fn task(id: &str) -> &'static Task {
    &KNOWN.tasks[id]
}

fn with(values: &[(&str, &str)]) -> BTreeMap<String, String> {
    values
        .iter()
        .map(|(key, said)| ((*key).to_owned(), (*said).to_owned()))
        .collect()
}

fn sent(id: &str, values: &[(&str, &str)], live: &Live) -> Vec<Value> {
    let task = task(id);
    let given = given(task, &with(values), live).unwrap();
    let route = task.route(live, &given).expect("there is a way");
    route
        .run
        .iter()
        .map(|run| live.message(run, &given))
        .collect()
}

fn sound(sonar: Value) -> Live<'static> {
    live(json!({
        "sonar": sonar,
        "audio": {
            "output": {"id": "{0.a}", "volume": 40, "devices": [{"id": "{0.a}", "name": "Speakers (Realtek)"}, {"id": "{0.b}", "name": "Headset (Jabra Evolve2)"}]},
            "input": {"id": "{1.a}", "devices": [{"id": "{1.a}", "name": "Microphone (Jabra Evolve2)"}]},
            "apps": [{"name": "Spotify", "volume": 80, "muted": false}],
        },
    }))
}

fn sonar(mode: &str) -> Value {
    json!({
        "running": true, "mode": mode,
        "outputs": [{"id": "{0.a}", "name": "Speakers (Realtek)"}, {"id": "{0.b}", "name": "Headset (Jabra Evolve2)"}, {"id": "{0.c}", "name": "TV"}],
        "inputs": [{"id": "{1.a}", "name": "Microphone (Jabra Evolve2)"}],
        "routes": {"game": "{0.a}", "chat": "{0.a}", "mic": "{1.a}"},
        "streams": {"monitoring": "{0.b}", "streaming": "{0.a}"},
        "channels": [{"id": "master", "name": "Master", "volume": 55, "muted": false}, {"id": "game", "name": "Game", "volume": 70, "muted": false}],
    })
}

#[test]
fn every_task_is_whole() {
    assert!(KNOWN.tasks.len() > 500 && KNOWN.facts.len() > 200);
    for (id, task) in &KNOWN.tasks {
        assert!(!task.routes.is_empty() && !task.said.is_empty(), "{id}");
        let asks = task
            .routes
            .iter()
            .filter_map(|route| route.risk)
            .chain([task.risk])
            .any(|risk| matches!(risk, Risk::Lasting | Risk::Sends | Risk::Session));
        assert_eq!(asks, task.ask.is_some(), "{id}");
        assert_eq!(task.answer.is_some(), task.done.is_empty(), "{id}");
        for back in task.backs() {
            let to = KNOWN
                .tasks
                .get(&back.task)
                .unwrap_or_else(|| panic!("{id}"));
            assert!(back.was.keys().all(|key| to.want(key).is_some()), "{id}");
            assert!(
                back.flip.as_ref().is_none_or(|key| to.want(key).is_some()),
                "{id}"
            );
        }
        for want in &task.values {
            assert_eq!(
                want.is == Is::Name,
                !want.from.is_empty(),
                "{id} {}",
                want.key
            );
            assert_eq!(want.is == Is::Choice, !want.choices.is_empty(), "{id}");
        }
    }
    for (id, fact) in &KNOWN.facts {
        assert!(!fact.tells.ways.is_empty() && !fact.said.is_empty(), "{id}");
        assert_eq!(fact.of.is_some(), !fact.from.is_empty(), "{id}");
    }
}

#[test]
fn a_question_about_one_thing_is_answered_for_that_one() {
    let live = live(json!({"drives": [
        {"name": "C:", "used": 60, "total": 100},
        {"name": "D:", "used": 10, "total": 50},
    ]}));
    let fact = &KNOWN.facts["drive-free"];
    let want = Want::named("drive", &fact.from);
    for said in ["d", "d drive", "my D: drive", "the D drive"] {
        let Pick::One(held) = names::pick(&want, said, &live, &Given::new()) else {
            panic!("{said}")
        };
        let given = Given::from([("of".to_owned(), *held)]);
        assert_eq!(tell::tell(&fact.tells, &live, &given), "D: has 40 GB free");
    }
    assert_eq!(
        KNOWN.facts["event-where"].from,
        ["calendar.events[kind!=task]|title", "calendar.feeds|title"]
    );
}

#[test]
fn every_topic_and_action_a_task_uses_is_in_slate() {
    let slate = serde_json::from_str::<Value>(include_str!("../slate.json")).unwrap();
    let has = |list: &str, name: &str| {
        slate[list]
            .as_array()
            .unwrap()
            .iter()
            .any(|one| one == name)
    };
    let mut lost = BTreeSet::new();
    let facts = KNOWN.facts.iter().map(|(id, fact)| (id, fact.topics()));
    let tasks = KNOWN.tasks.iter().map(|(id, task)| (id, task.topics()));
    for (id, topics) in tasks.chain(facts) {
        lost.extend(
            topics
                .into_iter()
                .filter(|topic| !matches!(*topic, "tablet" | "assistant") && !has("topics", topic))
                .map(|topic| (topic, id.clone())),
        );
    }
    for (id, task) in &KNOWN.tasks {
        lost.extend(
            task.routes
                .iter()
                .flat_map(|route| &route.run)
                .filter_map(|run| run["act"].as_str()?.split('.').next())
                .filter(|act| {
                    !matches!(*act, "board" | "tablet" | "assistant") && !act.starts_with('{')
                })
                .filter(|act| !has("actions", act))
                .map(|act| (act, id.clone())),
        );
    }
    assert_eq!(lost, BTreeSet::new());
}

#[test]
fn every_special_value_a_task_uses_is_known() {
    let known = include_str!("special.rs");
    let lost = concat!(
        include_str!("tasks/home.json"),
        include_str!("tasks/media.json"),
        include_str!("tasks/pc.json"),
        include_str!("tasks/sound.json"),
        include_str!("tasks/studio.json"),
        include_str!("tasks/time.json"),
        include_str!("tasks/work.json"),
    )
    .split("{=@")
    .skip(1)
    .filter_map(|rest| rest.split([':', '}']).next())
    .filter(|name| !known.contains(&format!("\"{name}\"")))
    .collect::<BTreeSet<_>>();
    assert_eq!(lost, BTreeSet::new());
}

#[test]
fn every_setting_and_panel_a_task_uses_is_on_the_tablet() {
    let catalogue = serde_json::from_str::<Value>(include_str!(
        "../../../../agent/src/board/catalogue.test.json"
    ))
    .unwrap();
    let app = include_str!(
        "../../../../android/app/src/main/java/com/projectgraphite/slate/ui/VoiceSteps.kt"
    );
    let tools = include_str!(
        "../../../../android/app/src/main/java/com/projectgraphite/slate/ui/HandsSheets.kt"
    );
    let mut lost = Vec::new();
    for (id, task) in &KNOWN.tasks {
        let choices = |filled: &Value| {
            let filled = filled.as_str().unwrap_or_default();
            let key = filled.trim_matches(['{', '}']);
            match task.want(key).filter(|_| filled.starts_with('{')) {
                Some(want) => want.choices.iter().map(|(id, _)| id.clone()).collect(),
                None => vec![filled.to_owned()],
            }
        };
        for run in task.routes.iter().flat_map(|route| &route.run) {
            let does = |code: &str, name: &str| code.contains(&format!("\"{name}\" ->"));
            match (run["act"].as_str(), run["op"].as_str()) {
                (Some("board"), Some("setting")) => {
                    for key in choices(&run["key"]) {
                        let known = catalogue["settings"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|one| one["key"] == *key);
                        let can = known.map(|one| one["choices"].as_array().unwrap());
                        let fits = |value: &String| {
                            can.is_some_and(|can| {
                                can.is_empty() || can.iter().any(|one| one[0] == **value)
                            })
                        };
                        let values = match run["value"].as_str() {
                            Some("{on}" | "{from}" | "{to}") if known.is_some() => Vec::new(),
                            _ => choices(&run["value"]),
                        };
                        lost.extend(
                            values
                                .into_iter()
                                .filter(|value| !fits(value))
                                .map(|value| format!("{id}: {key} {value}")),
                        );
                    }
                }
                (Some("tablet"), _) => {
                    let step = run["do"].as_str().unwrap();
                    let (code, names) = match step {
                        "openSheet" => (app, choices(&run["sheet"])),
                        "toolSheet" => (tools, choices(&run["what"])),
                        "key" => (app, choices(&run["what"])),
                        _ => (app, Vec::new()),
                    };
                    let missing = |name: &String| !does(code, name) && name != "timers";
                    lost.extend(names.into_iter().filter(missing));
                    lost.extend((!does(app, step)).then(|| step.to_owned()));
                }
                _ => {}
            }
        }
    }
    assert_eq!(lost, Vec::<String>::new());
}

#[test]
fn the_next_output_depends_on_who_plays_the_sound() {
    assert_eq!(
        sent("output-next", &[], &sound(json!({"running": false}))),
        [json!({"act": "audio.swap", "side": "output"})]
    );
    assert_eq!(
        sent("output-next", &[], &sound(sonar("classic"))),
        [json!({"act": "sonar.swap", "channel": "output"})]
    );
    assert_eq!(
        sent("output-next", &[], &sound(sonar("stream"))),
        [json!({"act": "sonar.route", "mix": "monitoring", "id": "{0.c}"})]
    );
}

#[test]
fn the_volume_is_the_one_that_is_heard() {
    let volume = |live: &Live| sent("volume-set", &[("level", "thirty")], live);
    assert_eq!(
        volume(&sound(json!({"running": false}))),
        [json!({"act": "audio.volume", "side": "output", "value": 30})]
    );
    assert_eq!(
        volume(&sound(sonar("classic"))),
        [json!({"act": "sonar.volume", "channel": "master", "value": 30})]
    );
}

#[test]
fn a_device_is_found_by_part_of_its_name() {
    let live = sound(sonar("stream"));
    assert_eq!(
        sent("output-choose", &[("device", "the jabra headset")], &live)[0]["id"],
        "{0.b}"
    );
    let trouble = given(task("output-choose"), &with(&[("device", "kettle")]), &live);
    assert!(matches!(trouble, Err(Trouble::Unknown(_))));
    let trouble = given(task("output-choose"), &with(&[]), &live);
    assert!(matches!(trouble, Err(Trouble::Missing(key, _)) if key == "device"));
}

#[test]
fn a_name_that_was_not_said_is_the_only_one_or_asked_for() {
    let timers = |names: &[(&str, i64)]| {
        let timers = names
            .iter()
            .map(|(name, ends)| json!({"id": *name, "name": *name, "endsAt": *ends}))
            .collect::<Vec<_>>();
        live(json!({"timers": {"timers": timers}}))
    };
    let named = |live: &Live, said: &[(&str, &str)]| {
        given(task("timer-start-saved"), &with(said), live).map(|given| text(&given["timer"].value))
    };
    assert_eq!(named(&timers(&[("Tea", 0)]), &[]).unwrap(), "Tea");
    assert_eq!(
        named(&timers(&[("Tea", 0)]), &[("timer", "the timer")]).unwrap(),
        "Tea"
    );
    let several = timers(&[("Tea", 0), ("Pasta", 9)]);
    let Err(Trouble::Missing(_, names)) = named(&several, &[]) else {
        panic!("one was chosen");
    };
    assert_eq!(names, ["Pasta", "Tea"]);
    let running = given(task("timer-pause"), &with(&[("timer", "timer")]), &several).unwrap();
    assert_eq!(running["timer"].value, "Pasta");
}

#[test]
fn the_pages_go_round() {
    let mut live = live(json!({}));
    live.tablet = json!({"pages": [{"id": "a"}, {"id": "b"}, {"id": "c"}], "page": {"id": "c"}});
    assert_eq!(sent("page-next", &[], &live)[0]["page"], "a");
    assert_eq!(sent("page-previous", &[], &live)[0]["page"], "b");
}

#[test]
fn what_was_before_is_kept_to_take_it_back() {
    let live = sound(sonar("classic"));
    let task = task("volume-set");
    let given = given(task, &with(&[("level", "90")]), &live).unwrap();
    let undo = way_back(task, task.undo.as_ref().unwrap(), &given, &live).unwrap();
    assert_eq!(undo.task, "volume-set");
    assert_eq!(undo.given["level"].value, 55);
    let task = &KNOWN.tasks["output-choose"];
    let given = super::given(task, &with(&[("device", "tv")]), &live).unwrap();
    let undo = way_back(task, task.undo.as_ref().unwrap(), &given, &live).unwrap();
    assert_eq!(undo.given["device"].value, "Speakers (Realtek)");
    let flipped = made(json!({"on": true}));
    let task = &KNOWN.tasks["streamer-mode"];
    let undo = way_back(task, task.undo.as_ref().unwrap(), &flipped, &live).unwrap();
    assert_eq!(undo.given["on"].value, false);
}

#[test]
fn something_new_can_be_taken_back_before_it_has_a_name() {
    let mut live = live(json!({}));
    live.fresh = "0a1b".to_owned();
    let mut new = 0;
    for (id, task) in KNOWN.tasks.iter().filter(|(id, _)| makes(id)) {
        let undo = way_back(task, task.undo.as_ref().unwrap(), &Given::new(), &live)
            .unwrap_or_else(|| panic!("{id}"));
        let sent = &KNOWN.tasks[&undo.task].routes[0].run[0];
        assert_eq!(live.message(sent, &undo.given)["id"], "0a1b", "{id}");
        new += 1;
    }
    assert!(makes("timer-new") && !makes("volume-set") && new > 5);
}

#[test]
fn a_line_is_taken_off_a_list_again_and_cut_from_a_note() {
    let undone = |checklist: bool| {
        let mut live = live(json!({
            "notes": {"notes": [{"id": "n", "name": "Packing", "text": "Passport", "checklist": checklist, "items": []}]},
        }));
        live.fresh = "0a1b".to_owned();
        let task = task("note-add-text");
        let given = given(
            task,
            &with(&[("note", "packing"), ("text", "socks")]),
            &live,
        )
        .unwrap();
        let back = task
            .backs()
            .find(|back| (back.task == "item-remove") == checklist);
        let undo = way_back(task, back.unwrap(), &given, &live).unwrap();
        let to = &KNOWN.tasks[&undo.task];
        live.message(&to.route(&live, &undo.given).unwrap().run[0], &undo.given)
    };
    assert_eq!(
        undone(true),
        json!({"act": "pad.note.item.remove", "id": "n", "item": "0a1b"})
    );
    assert_eq!(
        undone(false),
        json!({"act": "pad.note.save", "id": "n", "text": "Passport"})
    );
}

#[test]
fn it_stands_for_what_was_just_made() {
    for said in [
        "pause it",
        "make that two hours",
        "turn that off",
        "delete that",
    ] {
        let word = names::stands_for_it(said).unwrap();
        assert!(
            ["it", "that"].contains(&&said[word.from..word.to]),
            "{said}"
        );
    }
    for said in [
        "what time is it",
        "undo that",
        "is that song new",
        "what is that",
    ] {
        assert_eq!(names::stands_for_it(said), None, "{said}");
    }
    assert_eq!(called("pasta", "timer"), "the pasta timer");
    assert_eq!(called("Timer 2", "timer"), "the Timer 2");
}

#[test]
fn a_question_goes_on_with_something_else() {
    let on = |before: &str, said: &str| asked_on(before, said).unwrap_or_default();
    assert_eq!(
        on("How hot is the graphics card?", "and the processor?"),
        "How hot is the processor"
    );
    assert_eq!(
        on("what is on today", "what about tomorrow"),
        "what is on tomorrow"
    );
    assert_eq!(
        on("what's the weather in Cairo", "And in Tokyo"),
        "what's the weather in Tokyo"
    );
    assert_eq!(
        on("how loud is Discord", "how about Spotify"),
        "how loud is Spotify"
    );
    assert_eq!(asked_on("how loud is Discord", "make it louder"), None);
}

#[test]
fn a_length_is_not_taken_for_a_name() {
    let mut live = live(json!({
        "timers": {"timers": [{"id": "a", "name": "tea"}, {"id": "b", "name": "pasta", "millis": 600_000, "endsAt": 5}]},
    }));
    live.recent = HashMap::from([("timer".to_owned(), json!("b"))]);
    let words = with(&[("timer", "eight minutes"), ("length", "eight minutes")]);
    let task = task("timer-length");
    let given = given(task, &words, &live).unwrap();
    assert_eq!(given["timer"].value, "pasta");
    assert_eq!(given["length"].value, 480);
    let sent = |live: &Live| live.message(&task.route(live, &given).unwrap().run[0], &given);
    assert_eq!(
        sent(&live),
        json!({"act": "pad.timer.start", "id": "b", "millis": 480_000})
    );
    let undo = way_back(task, task.undo.as_ref().unwrap(), &given, &live).unwrap();
    assert_eq!(undo.given["length"].value, 600);
}

#[test]
fn a_task_is_named_without_what_stands_in_brackets() {
    assert_eq!(meaning("timer-longer").unwrap(), "Add minutes to a timer");
    let mix = KNOWN.tasks["spotify-radio"].means.as_str();
    assert_eq!(
        in_short(mix),
        "Start a mix of similar songs from the current one"
    );
}

#[test]
fn time_is_added_to_what_is_left_of_a_timer() {
    let mut live = live(json!({
        "timers": {"timers": [
            {"id": "a", "name": "tea", "millis": 600_000, "endsAt": 400_000},
            {"id": "b", "name": "pasta", "millis": 600_000, "endsAt": 0, "left": 0},
        ]},
    }));
    live.now = 100_000;
    let sent = |id: &str, timer: &str| {
        let task = task(id);
        let given = given(task, &with(&[("timer", timer), ("by", "2 minutes")]), &live).unwrap();
        live.message(&task.route(&live, &given).unwrap().run[0], &given)
    };
    assert_eq!(
        sent("timer-longer", "tea"),
        json!({"act": "pad.timer.start", "id": "a", "millis": 420_000})
    );
    assert_eq!(
        sent("timer-shorter", "pasta"),
        json!({"act": "pad.timer.save", "id": "b", "millis": 480_000})
    );
}

#[test]
fn what_was_done_is_said_with_its_values() {
    let live = sound(sonar("classic"));
    let line_of = |id: &str, values: &[(&str, &str)]| {
        let task = task(id);
        line(
            &task.done,
            task,
            &given(task, &with(values), &live).unwrap(),
            &live,
        )
    };
    assert_eq!(
        line_of("volume-set", &[("level", "30")])
            .matches("30")
            .count(),
        1
    );
    assert!(line_of("output-choose", &[("device", "tv")]).contains("TV"));
    let timer = Given::from([("timer".to_owned(), Held::plain("timer".into()))]);
    assert_eq!(
        line(
            &task("timer-pause").done,
            task("timer-pause"),
            &timer,
            &live
        ),
        "The timer is paused"
    );
    let twice = Given::from([("timer".to_owned(), Held::plain("Duran Duran".into()))]);
    assert_eq!(
        line(
            &task("timer-pause").done,
            task("timer-pause"),
            &twice,
            &live
        ),
        "The Duran Duran timer is paused"
    );
    let theme = task("set-theme");
    let (key, name) = &theme.values[0].choices[0];
    let set = Given::from([("value".to_owned(), Held::plain(key.as_str().into()))]);
    assert!(line(&theme.done, theme, &set, &live).contains(name.split(',').next().unwrap()));
    for (id, task) in &KNOWN.tasks {
        let shown = task
            .values
            .iter()
            .map(|want| {
                let value = match want.is {
                    Is::On => json!(true),
                    Is::Number | Is::Percent => json!(7),
                    _ => json!("Seven"),
                };
                (want.key.clone(), value)
            })
            .collect::<Map<_, _>>();
        for template in [Some(&task.done), task.ask.as_ref()].into_iter().flatten() {
            let line = tell::render(template, &shown.clone().into(), &live);
            assert!(
                line.as_ref()
                    .is_some_and(|line| !line.contains(['{', '[', ']'])),
                "{id}: {template} → {line:?}"
            );
        }
    }
}

struct Quiet;

impl Mind for Quiet {
    fn read(&self, sentences: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        Ok(vec![vec![0.; 384]; sentences.len()])
    }

    fn answer(&self, _: &str, _: &str) -> Result<Told, String> {
        Err("The model was not needed here".to_owned())
    }
}

#[derive(Default)]
struct Pc {
    topics: Value,
    boards: Value,
    slate: OnceLock<Arc<Slate>>,
    done: Mutex<Vec<Value>>,
}

struct Line(Arc<Pc>);

impl Write for Line {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let asked = serde_json::from_slice::<Value>(bytes).unwrap();
        let value = match asked["t"].as_str().unwrap() {
            "read" => json!({"values": self.0.topics}),
            "boards" => self.0.boards.clone(),
            "do" => {
                let act = asked["do"]["act"].as_str().unwrap();
                if act != "agenda.range"
                    && !names::sources()
                        .keys()
                        .any(|from| from.contains(&format!("ask {act}")))
                {
                    self.0.done.lock().unwrap().push(asked["do"].clone());
                }
                Value::Null
            }
            "change" => {
                self.0.done.lock().unwrap().push(asked["change"].clone());
                Value::Null
            }
            other => panic!("{other} was not expected"),
        };
        let pc = self.0.clone();
        thread::spawn(move || {
            pc.slate
                .wait()
                .answered(&json!({"id": asked["id"], "value": value}));
        });
        Ok(bytes.len())
    }

    fn write_all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.write(bytes).map(drop)
    }

    fn write_fmt(&mut self, line: std::fmt::Arguments<'_>) -> std::io::Result<()> {
        self.write_all(line.to_string().as_bytes())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Folder(std::path::PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn room(name: &str, topics: Value, boards: Value) -> (Arc<Pc>, Arc<Room>, Folder) {
    let folder =
        std::env::temp_dir().join(format!("slate-assistant-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let pc = Arc::new(Pc {
        topics,
        boards,
        ..Pc::default()
    });
    let hello = json!({"folder": folder});
    let slate = Arc::new(Slate::new(&hello, Box::new(Line(pc.clone()))));
    let _ = pc.slate.set(slate.clone());
    let room = Arc::new(Room::new(slate, Box::new(Quiet)));
    room.silence(true).unwrap();
    (pc, room, Folder(folder))
}

fn understood(room: &Room, question: Value, answer: Value) {
    room.teach().unwrap();
    room.remember(
        serde_json::from_value(question).unwrap(),
        serde_json::from_value(answer).unwrap(),
    );
}

#[test]
fn a_doubtful_task_is_asked_about_and_not_done() {
    let (pc, room, _folder) = room("doubtful", json!({}), json!({}));
    understood(
        &room,
        json!({"text": "make it cosy in here"}),
        json!({"steps": [{"id": "lock-pc"}], "near": ["displays-off", "lock-pc", "mic-mute"], "sure": 0.3}),
    );
    let said = json!({"device": "doubtful", "text": "make it cosy in here"});
    let answer = super::heard(&room, &said).unwrap();
    assert_eq!(answer["did"], Value::Null);
    let maybe = answer["maybe"].as_array().unwrap();
    assert_eq!(
        maybe.iter().map(|one| &one["id"]).collect::<Vec<_>>(),
        ["lock-pc", "displays-off", "mic-mute"]
    );
    assert_eq!(*pc.done.lock().unwrap(), Vec::<Value>::new());
    assert_eq!(foresees(&room, &said).unwrap()["sure"], false);
}

#[test]
fn a_command_slate_knows_is_done_with_its_values_and_taken_back() {
    let audio = json!({"output": {"id": "a", "volume": 40, "muted": false, "devices": [{"id": "a", "name": "Speakers"}]}});
    let (pc, room, _folder) = room(
        "known",
        json!({"audio": audio, "sonar": {"running": false}}),
        json!({}),
    );
    let hear = |text: &str, command: Value| {
        super::heard(
            &room,
            &json!({"device": "known", "text": text, "command": command}),
        )
        .unwrap()
    };
    let volume = |value: u8| json!({"act": "audio.volume", "side": "output", "value": value});
    let done = hear(
        "volume 70",
        json!({"id": "volume", "slots": {"number": 70}}),
    );
    assert_eq!(done["undo"], true);
    assert_eq!(*pc.done.lock().unwrap(), [volume(70)]);
    assert!(hear("tea time", json!({"id": "own-1", "own": true})).is_null());
    assert!(
        hear(
            "open steam",
            json!({"id": "open", "slots": {"app": "Steam"}})
        )
        .is_null()
    );
    hear("undo that", Value::Null);
    assert_eq!(*pc.done.lock().unwrap(), [volume(70), volume(40)]);
}

#[test]
fn taking_back_asks_first_when_it_opens_or_sends_something() {
    let input = json!({"id": "m", "volume": 90, "muted": false, "devices": [{"id": "m", "name": "Desk microphone"}]});
    let topics = json!({"audio": {"input": input}, "sonar": {"running": false}});
    let (pc, room, _folder) = room("microphone", topics, json!({}));
    let talk = super::Conversation {
        room: &room,
        device: "microphone",
    };
    let done = || pc.done.lock().unwrap().len();
    for (said, agreed, more) in [("no", false, 0), ("yes", true, 1)] {
        talk.does("mute my mic", &json!({"task": "mic-mute"}))
            .unwrap();
        let before = done();
        let asks = talk.undo("undo that").unwrap();
        assert_eq!(asks["sure"], "Unmute your microphone for every program?");
        assert_eq!(done(), before);
        talk.replied(said, Some(agreed)).unwrap().unwrap();
        assert_eq!(done(), before + more);
    }
}

#[test]
fn something_new_is_taken_back_only_while_it_is_as_it_was_made() {
    let (_, room, _folder) = room("grown", json!({}), json!({}));
    let live = looking(&room, "grown", "");
    let made = made(json!({"text": "the wifi code"}));
    let task = task("note-new");
    let undo = way_back(task, task.undo.as_ref().unwrap(), &made, &live).unwrap();
    let id = undo.made.as_ref().unwrap()["id"].clone();
    let is_kept = |text: &str, items: Value| {
        let note = json!({"id": id, "name": "", "text": text, "items": items});
        undo.has_grown(&super::tests::live(json!({"notes": {"notes": [note]}})))
    };
    assert!(!is_kept("the wifi code", json!([])));
    assert!(is_kept("the wifi code is 1234", json!([])));
    assert!(is_kept(
        "the wifi code",
        json!([{"id": "i", "text": "router"}])
    ));
}

#[test]
fn a_new_timer_or_habit_can_be_taken_back_until_a_day_is_ticked() {
    let (_, room, _folder) = room("fresh", json!({}), json!({}));
    let live = looking(&room, "fresh", "");
    let grown = |id: &str, given: Value, topic: &str, list: &str, mut one: Value| {
        let task = task(id);
        let undo = way_back(task, task.undo.as_ref().unwrap(), &made(given), &live).unwrap();
        one["id"] = undo.made.as_ref().unwrap()["id"].clone();
        undo.has_grown(&super::tests::live(json!({topic: {list: [one]}})))
    };
    let timer = json!({"name": "", "millis": 600_000});
    assert!(!grown(
        "timer-new",
        json!({"length": "10 minutes"}),
        "timers",
        "timers",
        timer
    ));
    let alarm = json!({"name": "", "hour": 7, "minute": 0, "days": []});
    assert!(!grown(
        "alarm-set",
        json!({"time": "7:00"}),
        "timers",
        "alarms",
        alarm
    ));
    let habit = |days: u8, ticked: bool| {
        let one = json!({"name": "Read", "perWeek": days, "recent": [false, ticked]});
        let given = json!({"name": "Read", "times": 7});
        grown("habit-add", given, "habits", "habits", one)
    };
    assert!(!habit(7, false));
    assert!(habit(7, true));
    assert!(habit(3, false));
}

#[test]
fn a_script_is_confirmed_and_a_scene_is_not() {
    let live = live(json!({}));
    let risk = |id: &str| {
        let given = Given::from([(
            "device".to_owned(),
            Held {
                of: json!({"id": id}),
                ..Held::plain("Movie night".into())
            },
        )]);
        ["home-run", "home-on", "home-toggle"].map(|id| task(id).route(&live, &given).unwrap().risk)
    };
    assert_eq!(risk("script.movie_night"), [Some(Risk::Lasting); 3]);
    assert_eq!(risk("scene.movie_night"), [None; 3]);
    assert_eq!(risk("input_button.gate")[2], Some(Risk::Lasting));
}

#[test]
fn thanks_starts_nothing() {
    let (pc, room, _folder) = room("thanks", json!({}), json!({}));
    let said = json!({"device": "thanks", "text": "thanks", "idle": true});
    assert_eq!(super::heard(&room, &said), Ok(Value::Null));
    assert!(pc.done.lock().unwrap().is_empty());
}

#[test]
fn a_page_on_the_web_gets_a_whole_address() {
    let live = live(json!({}));
    let url = |id: &str, given: Value| {
        address(&task(id).routes[0].run[0], &made(given), &live)["url"].clone()
    };
    assert_eq!(
        url("web-search", json!({"text": "salt & pepper"})),
        "https://www.google.com/search?q=salt%20%26%20pepper"
    );
    assert_eq!(
        url("open-website", json!({"url": "example.com"})),
        "https://example.com"
    );
}

#[test]
fn names_are_found_in_what_was_said() {
    let live = live(json!({
        "audio": {"output": {"devices": [{"id": "a", "name": "Headset (Jabra Evolve2)"}]}, "apps": [{"name": "Google Chrome"}, {"name": "Discord"}]},
        "notes": {"notes": [{"id": "n", "name": "Shopping", "items": [{"id": "i", "text": "socks"}]}]},
        "timers": {"timers": [{"id": "t", "name": "Timer"}]},
        "drives": [{"name": "C:"}],
        "batteries": [{"name": "Razer DeathAdder V3 Pro", "kind": "mouse", "label": null}],
    }));
    let index = Index::new(&live);
    assert_eq!(
        index.known("tick the socks")["socks"],
        BTreeSet::from(["list item"])
    );
    let known = index.known("mute discord and put the shopping list on the jabra");
    assert!(known["discord"].contains("app with sound"));
    assert!(known["shopping"].contains("note"));
    assert!(known["jabra"].iter().any(|kind| kind.contains("speaker")));
    assert_eq!(known.len(), 3);
    assert_eq!(
        index.known("how full is drive C")["c"],
        BTreeSet::from(["drive"])
    );
    assert_eq!(
        index.known("how much is left on C")["c"],
        BTreeSet::from(["drive"])
    );
    assert!(index.known("how charged is my mouse")["mouse"].contains("wireless device"));
    assert_eq!(index.known("play it in c"), BTreeMap::new());
    assert_eq!(index.known("set a timer for ten minutes"), BTreeMap::new());
    assert!(index.known("pause the timer")["timer"].contains("timer"));
    let known = index.known("delete that note");
    assert_eq!(known["note"], BTreeSet::from(["note"]));
    assert_eq!(index.known("write a note that says hello"), BTreeMap::new());
}

#[test]
#[ignore = "prints everything the models are taught"]
fn show_what_is_taught() {
    let tasks = KNOWN.tasks.values().map(Task::lesson);
    let facts = KNOWN.facts.values().map(Fact::lesson);
    println!(
        "{}",
        json!({"skills": tasks.chain(facts).collect::<Vec<_>>()})
    );
}

#[test]
fn what_an_action_reads_is_the_answer() {
    let said = |id: &str, result: Value| {
        let mut live = live(json!({}));
        live.result = result;
        tell::tell(task(id).answer.as_ref().unwrap(), &live, &Given::new())
    };
    assert_eq!(
        said(
            "events-on-dates",
            json!({"events": [
            {"kind": "event", "title": "Dentist", "start": "2025-12-26T10:00:00+02:00"},
            {"kind": "task", "title": "Taxes", "start": "2025-12-26T10:00:00+02:00"},
        ], "feeds": [{"title": "Holiday", "allDay": true, "start": "2025-12-26"}]})
        ),
        "Holiday tomorrow. Dentist tomorrow at 10:00"
    );
    assert_eq!(
        said("events-on-dates", json!({"events": [], "feeds": []})),
        "Nothing is planned then"
    );
    assert_eq!(
        said("lowest-battery", json!("Mouse is at 12%")),
        "Mouse is at 12%"
    );
    let chat = (1..=7)
        .map(|at| json!({"author": "Kira", "text": format!("line {at}")}))
        .collect::<Vec<_>>();
    assert_eq!(
        said("discord-read-chat", json!({"messages": chat})),
        "Kira: line 3. Kira: line 4. Kira: line 5. Kira: line 6. Kira: line 7"
    );
    let long = said(
        "news-article",
        json!({"title": "News", "paragraphs": ["A sentence of words. ".repeat(60)]}),
    );
    assert!(long.ends_with("words. …") && long.chars().count() < 610);
    assert_eq!(
        said(
            "process-details",
            json!({"title": "Discord", "count": 6, "priority": "normal", "started": 1_766_678_000, "parent": null, "efficiency": false})
        ),
        "Discord runs 6 processes at normal priority, started at 17:53"
    );
}
