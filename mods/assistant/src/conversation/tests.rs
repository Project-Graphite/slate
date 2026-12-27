use super::paths::tests::{given as made, live};
use super::*;
use crate::engine::skills::{Exchange, Mind, Talks, Told};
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
    assert!(KNOWN.tasks.len() > 400 && KNOWN.facts.len() > 200);
    for (id, task) in &KNOWN.tasks {
        assert!(!task.routes.is_empty() && !task.said.is_empty(), "{id}");
        assert_eq!(task.risk.asks(), task.ask.is_some(), "{id}");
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
                        let settings = catalogue["settings"].as_array().unwrap();
                        let pieces = settings
                            .iter()
                            .filter_map(|one| one["sets"].as_object())
                            .flat_map(|sets| sets.values())
                            .filter_map(|set| set[&*key].as_str())
                            .collect::<Vec<_>>();
                        let known = settings
                            .iter()
                            .find(|one| one["key"] == *key)
                            .map(|one| {
                                let choices = one["choices"].as_array().unwrap();
                                choices.iter().filter_map(|one| one[0].as_str()).collect()
                            })
                            .or((!pieces.is_empty()).then_some(pieces));
                        lost.extend(known.is_none().then(|| format!("{id}: {key}")));
                        let fits = |value: &String| {
                            known.as_ref().is_some_and(|known| {
                                known.is_empty() || known.contains(&value.as_str())
                            })
                        };
                        let values = match run["value"].as_str() {
                            Some("{on}" | "{from}" | "{to}") => Vec::new(),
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
fn a_monitor_goes_off_through_the_mod_that_has_a_key_for_it() {
    let live = |keys: Value| {
        live(json!({
            "monitors": {"monitors": [{"id": "{0.1}", "name": "U2723QE"}, {"id": "{0.2}", "name": "24G2SP"}]},
            "personal": {"keys": keys},
        }))
    };
    let known = live(json!([
        {"act": "case.lights", "title": "Lights", "on": true},
        {"act": "case.left", "title": "U2723QE", "on": true, "monitor": "{0.1}"},
        {"act": "case.right", "title": "24G2SP", "on": false, "monitor": "{0.2}"},
    ]));
    let named = |live: &Live, name: &str| {
        let Pick::One(held) =
            names::pick(&task("monitor-off").values[0], name, live, &Given::new())
        else {
            panic!("{name}")
        };
        Given::from([("monitor".to_owned(), *held)])
    };
    let run = |id: &str, name: &str| {
        let given = named(&known, name);
        task(id)
            .route(&known, &given)
            .map(|route| known.message(&route.run[0], &given))
    };
    assert_eq!(
        run("monitor-off", "U2723QE"),
        Some(json!({"act": "case.left", "on": false}))
    );
    assert_eq!(
        run("monitor-on", "24G2SP"),
        Some(json!({"act": "case.right", "on": true}))
    );
    assert_eq!(run("monitor-off", "24G2SP"), None);
    let without = live(json!([{"act": "case.lights", "title": "Lights", "on": true}]));
    let given = named(&without, "U2723QE");
    assert!(task("monitor-off").route(&without, &given).is_none());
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
struct Talker(Mutex<Vec<(String, Vec<Exchange>, String)>>);

impl Mind for Arc<Talker> {
    fn read(&self, sentences: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        Quiet.read(sentences)
    }

    fn answer(&self, prompt: &str, grammar: &str) -> Result<Told, String> {
        Quiet.answer(prompt, grammar)
    }

    fn talks(&self) -> Talks {
        Talks::Ready
    }

    fn talk(&self, system: &str, before: &[Exchange], said: &str) -> Result<String, String> {
        let mut heard = self.0.lock().unwrap();
        heard.push((system.to_owned(), before.to_vec(), said.to_owned()));
        Ok("**Because** of the air.\n\nIt scatters blue light. And then it goes on and".to_owned())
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
    room_with(name, topics, boards, Box::new(Quiet))
}

fn room_with(
    name: &str,
    topics: Value,
    boards: Value,
    mind: Box<dyn Mind>,
) -> (Arc<Pc>, Arc<Room>, Folder) {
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
    let room = Arc::new(Room::new(slate, mind));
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
        json!({"steps": [{"id": "lock-pc"}], "near": ["displays-off", "lock-pc", "mic-mute"], "sure": 0.3, "like": 0.8}),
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
fn a_suggestion_names_what_was_said() {
    let said = |id, values| super::said_with(id, &with(values));
    let game = said("launch-game", &[("game", "Call of Duty")]);
    assert_eq!(game.as_deref(), Some("Play Call of Duty"));
    assert_eq!(said("launch-game", &[]), None);
    assert_eq!(said("brightness-change", &[("by", "-25")]), None);
    assert_eq!(said("lock-pc", &[]), None);
}

#[test]
fn the_voice_is_chosen_or_switched_off_in_the_list() {
    let (_, room, _folder) = room("voice", json!({}), json!({}));
    let used = || {
        let all = super::opened(&room, &Value::Null)["rows"].clone();
        let rows = all.as_array().unwrap().iter();
        rows.filter(|row| row["note"] == "In use")
            .map(|row| row["press"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(used(), [json!({"silent": true})]);
    room.silence(false).unwrap();
    assert_eq!(used(), [json!({"voice": super::speak::VOICES[0].0})]);
    for (voice, _) in super::speak::VOICES {
        room.choose_voice(voice).unwrap();
        assert_eq!(used(), [json!({"voice": voice})]);
        assert!(!room.silent());
    }
    for (wanted, voice) in [
        ("woman", "Zoey"),
        ("man", "Easton"),
        ("man", "Hugh"),
        ("another", "Zoey"),
        ("another", "Harper"),
    ] {
        let wanted = json!({"act": "assistant.voice", "voice": wanted});
        room.act(&wanted).unwrap();
        assert_eq!(used(), [json!({"voice": voice})]);
    }
    room.silence(true).unwrap();
    assert_eq!(used(), [json!({"silent": true})]);
}

#[test]
fn everything_it_can_do_has_a_place_in_the_list() {
    let lost = KNOWN
        .tasks
        .values()
        .filter(|task| can::of_task(task).is_none());
    assert_eq!(
        lost.map(|task| &task.task).collect::<Vec<_>>(),
        Vec::<&String>::new()
    );
    let about_itself = KNOWN
        .facts
        .values()
        .filter(|fact| can::of_fact(fact).is_none());
    assert_eq!(
        about_itself
            .map(|fact| fact.fact.as_str())
            .filter(|fact| !fact.starts_with("cannot-"))
            .collect::<Vec<_>>(),
        [
            "about-language",
            "about-you",
            "can-do",
            "goodbye",
            "greeting",
            "how-are-you",
            "nothing-needed",
            "talk",
            "thanked",
            "told-off",
            "when-listening",
        ]
    );
}

#[test]
fn help_points_the_way_and_shows_how_things_are() {
    let sonar = json!({"running": false});
    let audio = json!({"output": {"id": "a", "volume": 30, "muted": false, "devices": [{"id": "a", "name": "Headset"}]}});
    let (_, room, _folder) = room(
        "list",
        json!({
            "off": {"topics": [], "actions": ["discord", "browse"], "mods": [{"name": "Discord", "actions": ["discord"]}]},
            "sonar": sonar,
            "audio": audio,
        }),
        json!({}),
    );
    let all = super::opened(&room, &Value::Null)["rows"].clone();
    let rows = all.as_array().unwrap();
    let row = |title: &str| rows.iter().find(|row| row["title"] == title).unwrap();
    assert_eq!(row("Discord")["note"], "Off");
    assert_eq!(row("Sound")["note"], Value::Null);
    assert_eq!(
        row("Ask me anything")["buttons"][0]["press"],
        json!({"talk": true})
    );
    assert!(!rows.iter().any(|row| row["head"] == "What you taught me"));
    let area = |area: &str| super::opened(&room, &json!({"area": area}));
    let sound = area("sound")["rows"].to_string();
    assert!(
        sound.contains("Right now") && sound.contains("Headset"),
        "{sound}"
    );
    assert!(
        area("discord")["rows"][0]["text"]
            .as_str()
            .unwrap()
            .contains("switched off")
    );
    for one in can::AREAS.iter() {
        let view = area(&one.area);
        assert_eq!(view["title"], one.name.as_str());
        assert!(!view["rows"].to_string().contains('“'), "{}", one.name);
    }
}

#[test]
fn what_it_cannot_do_is_not_done_and_a_question_needs_the_language_model() {
    let (pc, room, _folder) = room("lost", json!({}), json!({}));
    let hear = |text: &str, answer: Value| {
        understood(&room, json!({"text": text}), answer);
        super::heard(&room, &json!({"device": "lost", "text": text})).unwrap()
    };
    let order = hear(
        "please feed the cat",
        json!({"steps": [{"id": "lock-pc"}], "near": ["lock-pc"], "sure": 0.99, "like": 0.4}),
    );
    assert_eq!(order["unknown"], true);
    assert_eq!(order["answer"], "I cannot do that");
    assert_eq!(order["maybe"], Value::Null);
    let question = hear(
        "how far is the moon from my house",
        json!({"steps": [{"id": "?wifi-signal"}], "near": ["?wifi-signal"], "sure": 0.4, "like": 0.7}),
    );
    assert!(
        question["sure"]
            .as_str()
            .unwrap()
            .contains("language model")
    );
    let agreed = json!({"device": "lost", "text": "yes", "agreed": true});
    let gets = super::heard(&room, &agreed).unwrap();
    assert!(gets["did"].as_str().unwrap().starts_with("Getting it"));
    let itself = hear(
        "cheers for that pal",
        json!({"steps": [], "near": ["?thanked", "lock-pc"], "sure": 0.99, "like": 0.8}),
    );
    assert_eq!(itself["answer"], "You are welcome");
    assert_eq!(*pc.done.lock().unwrap(), Vec::<Value>::new());
}

#[test]
fn a_question_is_answered_from_memory_and_goes_on() {
    let talker = Arc::new(Talker::default());
    let (pc, room, _folder) = room_with("talk", json!({}), json!({}), Box::new(talker.clone()));
    let hear = |text: &str, near: Value| {
        understood(&room, json!({"text": text}), near);
        super::heard(&room, &json!({"device": "talk", "text": text})).unwrap()
    };
    let nothing = json!({"steps": [], "near": [], "sure": 0.9, "like": 0.2});
    let sky = hear("why is the sky blue", nothing.clone());
    assert_eq!(sky["answer"], "Because of the air. It scatters blue light");
    assert_eq!(sky["memory"], true);
    assert_eq!(sky["choices"], json!(["Look it up"]));
    let red =
        json!({"steps": [{"id": "?gpu-temp"}], "near": ["?gpu-temp"], "sure": 0.9, "like": 0.7});
    hear("and why is it red at night", red);
    let heard = talker.0.lock().unwrap().clone();
    assert_eq!(heard[1].1.len(), 1);
    assert_eq!(heard[1].1[0].0, "why is the sky blue");
    assert_eq!(heard[1].2, "and why is it red at night");
    let hot =
        json!({"steps": [{"id": "?gpu-temp"}], "near": ["?gpu-temp"], "sure": 0.9, "like": 0.9});
    let good = hear("what's a good temperature for a graphics card", hot);
    assert_eq!(good["memory"], true);
    let look = json!({"device": "talk", "text": "why is the sky blue"});
    super::heard(&room, &look).unwrap();
    hear("Look it up.", nothing);
    assert_eq!(
        pc.done.lock().unwrap()[0]["url"],
        "https://www.google.com/search?q=why%20is%20the%20sky%20blue"
    );
}

#[test]
fn it_never_pretends_to_know_or_to_have_done_something() {
    let talker = Arc::new(Talker::default());
    let topics =
        json!({"notes": {"notes": [{"id": "n", "title": "Trip", "text": "", "items": []}]}});
    let (_, room, _folder) = room_with("honest", topics, json!({}), Box::new(talker.clone()));
    let hear = |text: &str| {
        let nothing = json!({"steps": [], "near": [], "sure": 0.9, "like": 0.2});
        understood(&room, json!({"text": text}), nothing);
        super::heard(&room, &json!({"device": "honest", "text": text})).unwrap()
    };
    for (said, answer) in [
        ("is my sister at home", "I cannot see that"),
        ("where did that invoice go", "I cannot see that"),
        ("how many hours did I sleep", "I cannot see that"),
        ("water the plants", "I did not get that"),
        ("could you water the plants?", "I did not get that"),
        ("book me a haircut", "I cannot do that"),
        ("the green one not the other", "I did not get that"),
    ] {
        assert_eq!(hear(said)["answer"], answer, "{said}");
    }
    assert!(talker.0.lock().unwrap().is_empty());
    for said in [
        "can cats eat cheese",
        "could you recommend a film",
        "what should I cook for my mum",
        "I'm so tired today",
    ] {
        assert_eq!(hear(said)["memory"], true, "{said}");
    }
}

#[test]
fn a_sum_needs_no_model() {
    let (_, room, _folder) = room("sum", json!({}), json!({}));
    let sum = json!({"device": "sum", "text": "What's seventeen times twenty three?"});
    let answer = super::heard(&room, &sum).unwrap();
    assert_eq!(answer["answer"], "That is 391");
    assert_eq!(answer["memory"], Value::Null);
}

#[test]
fn what_is_switched_off_is_named() {
    let (pc, room, _folder) = room(
        "off",
        json!({"off": {"topics": [], "actions": ["obs"], "mods": [{"name": "OBS Studio", "actions": ["obs"]}]}}),
        json!({}),
    );
    understood(
        &room,
        json!({"text": "go live now"}),
        json!({"steps": [{"id": "obs-stream"}], "near": ["obs-stream"], "sure": 0.99, "like": 0.9}),
    );
    assert_eq!(
        super::heard(&room, &json!({"device": "off", "text": "go live now"})),
        Err("That needs OBS Studio, which is switched off in Slate on the PC".to_owned())
    );
    assert_eq!(*pc.done.lock().unwrap(), Vec::<Value>::new());
}

#[test]
fn help_from_slate_shows_what_it_can_do() {
    let (_, room, _folder) = room("help", json!({}), json!({}));
    let asked = json!({"device": "help", "text": "help", "command": {"id": "help", "slots": {}}});
    let answer = super::heard(&room, &asked).unwrap();
    assert!(
        answer["answer"]
            .as_str()
            .unwrap()
            .contains("in your own words")
    );
    assert_eq!(
        answer["then"][0]["run"],
        json!({"act": "tablet", "do": "modSheet", "mod": "assistant", "with": {"area": null}})
    );
}

#[test]
fn its_own_examples_need_no_model() {
    let known = |said: &str| super::by_heart(said).map(|known| known.steps[0].clone());
    let louder = known("Could you turn it up, please?").unwrap();
    assert_eq!(
        (louder.id.as_str(), &louder.with["by"]),
        ("volume-change", &"10".to_owned())
    );
    assert_eq!(known("How are you?").unwrap().id, "?how-are-you");
    assert_eq!(known("open the pod bay doors"), None);
}

#[test]
fn taking_back_is_understood_in_other_words() {
    for said in [
        "undo the past action.",
        "Can you undo that?",
        "undo",
        "please undo what you did",
    ] {
        assert!(super::undoes(said), "{said}");
    }
    for said in [
        "undo in Word",
        "what did you do",
        "undo the mute on Discord",
    ] {
        assert!(!super::undoes(said), "{said}");
    }
}

#[test]
fn a_note_is_not_written_from_the_order_to_write_one() {
    let mut live = live(json!({}));
    for (said, text) in [
        ("can you write a memo", "memo"),
        ("take a note", "take a note"),
    ] {
        live.said = said.to_owned();
        assert!(matches!(
            super::given(task("note-new"), &with(&[("text", text)]), &live),
            Err(super::Trouble::Missing(key, _)) if key == "text"
        ));
    }
}

#[test]
fn louder_never_makes_it_quieter() {
    for (id, said, number, wanted) in [
        (
            "volume-change",
            "I cannot hear it, make it higher",
            -25.,
            25.,
        ),
        ("volume-change", "bring it down", 10., -10.),
        ("brightness-change", "the screens are too dim, up", 10., 10.),
        ("item-move", "move milk up", -1., -1.),
    ] {
        assert_eq!(super::as_turned(number, id, said), wanted, "{said}");
    }
}

#[test]
fn a_length_that_was_said_is_not_read_as_none() {
    let mut live = live(json!({}));
    for (said, read, wanted) in [
        ("remind me an hour before events", "0 minutes", 60),
        ("remind me when events start", "0 minutes", 0),
        ("remind me when events start", "0", 0),
    ] {
        said.clone_into(&mut live.said);
        assert_eq!(
            sent("reminder-lead", &[("minutes", read)], &live)[0]["minutes"],
            wanted,
            "{said}"
        );
    }
}

#[test]
fn a_meeting_at_four_is_in_the_afternoon_and_has_no_day_in_its_name() {
    let live = live(json!({"calendar": {"state": "on", "writable": true}}));
    for (time, wanted) in [
        ("four", "16:00"),
        ("4 am", "04:00"),
        ("04:00", "04:00"),
        ("nine", "09:00"),
    ] {
        let said = [
            ("title", "meeting tomorrow"),
            ("date", "tomorrow"),
            ("time", time),
        ];
        let event = &sent("event-add", &said, &live)[0];
        assert_eq!(
            (&event["title"], &event["time"]),
            (&json!("meeting"), &json!(wanted))
        );
    }
}

#[test]
fn a_note_keeps_the_day_that_was_said() {
    let mut live = live(json!({}));
    for (said, what, wanted) in [
        (
            "take a note call the landlord on Monday",
            "call the landlord",
            "call the landlord on Monday",
        ),
        ("note buy milk in my notes", "buy milk", "buy milk"),
        ("note buy milk and open Spotify", "buy milk", "buy milk"),
    ] {
        said.clone_into(&mut live.said);
        assert_eq!(
            sent("note-new", &[("text", what)], &live)[0]["text"],
            wanted,
            "{said}"
        );
    }
}

#[test]
fn the_headset_is_known_by_its_kind() {
    let live = live(json!({
        "batteries": [{"name": "PRO X 2", "kind": "headset"}, {"name": "DeathAdder", "kind": "mouse"}],
        "audio": {"output": {"id": "a", "devices": [
            {"id": "a", "name": "Realtek Speakers"},
            {"id": "b", "name": "Speakers (PRO X 2)"},
        ]}},
    }));
    let chosen = |said| sent("output-choose", &[("device", said)], &live)[0]["id"].clone();
    assert_eq!(chosen("my headset"), "b");
    assert_eq!(chosen("headphones"), "b");
    assert_eq!(chosen("realtek"), "a");
}

#[test]
fn what_is_out_of_reach_is_told_instead_of_guessed() {
    let liked = |spotify: Value| {
        tell::tell(
            &KNOWN.facts["song-liked"].tells,
            &live(json!({"spotify": spotify})),
            &Given::new(),
        )
    };
    assert_eq!(
        liked(json!({"liked": true})),
        "Yes, it is in your liked songs"
    );
    assert_eq!(
        liked(json!({"why": "Stagehand is off"})),
        "Stagehand is off"
    );
    assert_eq!(liked(Value::Null), "I cannot read that now");
}

#[test]
fn the_game_is_the_one_that_runs() {
    let read = |said: &str, topics: Value| {
        let live = live(topics);
        super::naming_the_game(said, &live)
    };
    let plays = json!({"games": {"running": {"name": "Call of Duty"}}});
    for (said, wanted) in [
        (
            "switch back to the game",
            Some("switch back to Call of Duty"),
        ),
        (
            "turn the game volume up",
            Some("turn the Call of Duty volume up"),
        ),
        ("close the game", None),
        ("turn on the game mode", None),
        ("what a game", None),
    ] {
        assert_eq!(read(said, plays.clone()).as_deref(), wanted, "{said}");
    }
    assert_eq!(read("switch back to the game", json!({})), None);
    let mixes = json!({"sonar": {"running": true}, "games": plays["games"]});
    assert_eq!(read("turn the game volume up", mixes.clone()), None);
    assert!(read("switch back to the game", mixes).is_some());
}

#[test]
fn down_to_ten_is_not_down_by_ten() {
    let set = |id: &str, said: &str| {
        let by = with(&[("by", "-10")]);
        super::set_to(
            &Meant {
                id: id.to_owned(),
                with: by,
            },
            said,
        )
        .map(|step| (step.id, step.with))
    };
    let level = |level| with(&[("level", level)]);
    assert_eq!(
        set("volume-change", "take the volume down to ten"),
        Some(("volume-set".to_owned(), level("10")))
    );
    assert_eq!(
        set("brightness-change", "brightness up to 80"),
        Some(("brightness-set".to_owned(), level("80")))
    );
    assert_eq!(set("volume-change", "take the volume down by ten"), None);
    assert_eq!(set("countdown-change", "change the trip to 3"), None);
}

#[test]
fn a_program_that_is_no_game_is_opened_as_one() {
    let live = Live::new(
        1_766_678_400_000,
        |_| json!({"games": [{"id": "rl", "name": "Rocket League"}]}),
        |_| Ok(json!([{"id": "s", "name": "Spotify"}])),
    );
    let opened = |name| {
        let step = Meant {
            id: "launch-game".to_owned(),
            with: with(&[("game", name)]),
        };
        super::as_program(&step, &live).map(|step| step.id)
    };
    assert_eq!(opened("Spotify").as_deref(), Some("open-app"));
    assert_eq!(opened("Rocket League"), None);
    assert_eq!(opened("Tetris"), None);
}

#[test]
fn an_item_is_found_without_naming_its_list() {
    let notes = json!({"notes": [
        {"id": "a", "name": "Shopping", "checklist": true, "items": [{"id": "1", "text": "bread"}]},
        {"id": "b", "name": "Chores", "checklist": true, "items": [{"id": "2", "text": "laundry"}]},
    ]});
    let mut live = live(json!({"notes": notes}));
    live.said = "tick off laundry".to_owned();
    for values in [
        with(&[("item", "laundry"), ("note", "laundry")]),
        with(&[("item", "laundry")]),
    ] {
        let given = super::given(task("item-tick"), &values, &live).unwrap();
        assert_eq!(
            (&given["note"].of["id"], &given["item"].of["id"]),
            (&json!("b"), &json!("2"))
        );
    }
}

#[test]
fn a_window_that_is_not_there_does_not_close_another() {
    let open = json!({"windows": [{"id": 1, "app": "Notepad", "front": true}]});
    let mut live = live(json!({"windows": open}));
    live.said = "close chrome".to_owned();
    assert!(matches!(
        super::given(task("window-close"), &with(&[("window", "chrome")]), &live),
        Err(super::Trouble::Unknown(why)) if why == "Chrome is not open"
    ));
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
fn a_new_timer_or_alarm_can_be_taken_back() {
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
        "event-details",
        json!({"title": "Trip", "description": "A sentence of words. ".repeat(60)}),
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
