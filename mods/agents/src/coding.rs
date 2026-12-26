use crate::approvals::{self, Changed, Gate, Places, Switch};
use crate::common::{agent_name, ago, now_ms};
use crate::limits;
use crate::quotas::{Options, Quotas};
use crate::requests::{self, Sheet};
use crate::sessions::{self, Reader, Session};
use serde_json::{Value, json};
use slate_mod::{BANNERS, Mod, Slate};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const MOD: &str = "coding-agents";
const DECIDE: &str = "approvals.decide";
const PACE: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Latest {
    sessions: Vec<Session>,
    problems: Vec<String>,
}

pub struct Coding {
    slate: Arc<Slate>,
    gate: Arc<Gate>,
    switch: Arc<Switch>,
    quotas: Arc<Quotas>,
    latest: Mutex<Latest>,
    left: Mutex<bool>,
}

fn named(card: &Value, sessions: &[Session]) -> String {
    let (provider, id) = card["session"]
        .as_str()
        .and_then(|session| session.split_once(':'))
        .unwrap_or_default();
    let project = card["folder"]
        .as_str()
        .or_else(|| {
            sessions
                .iter()
                .find(|session| session.provider == provider && session.id == id)?
                .folder
                .as_deref()
        })
        .and_then(|folder| folder.rsplit(['/', '\\']).find(|part| !part.is_empty()));
    match project {
        Some(project) => format!("{}, {project}", agent_name(provider)),
        None => agent_name(provider).to_owned(),
    }
}

fn session_row(session: &Value, now: u64) -> Value {
    let provider = session["provider"].as_str().unwrap_or_default();
    let (icon, tone) = match session["state"].as_str() {
        Some("waiting") => ("bell", Some("accent")),
        Some("working") => ("sparkle", None),
        _ => ("message", Some("muted")),
    };
    let note = [
        Some(agent_name(provider).to_owned()),
        session["project"].as_str().map(str::to_owned),
        Some(ago(
            now.saturating_sub(session["at"].as_u64().unwrap_or_default())
        )),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ");
    json!({
        "title": session["title"].as_str().or_else(|| session["project"].as_str()).unwrap_or(agent_name(provider)),
        "sub": session["doing"],
        "note": note,
        "icon": icon,
        "tone": tone,
        "open": {"session": session["id"]},
        "of": {"agent": provider},
    })
}

fn sessions_view(
    sessions: &[Value],
    cards: &[(Value, String)],
    problems: &[String],
    now: u64,
) -> Value {
    let mut rows = problems
        .iter()
        .map(|problem| json!({"text": problem, "as": "quiet"}))
        .collect::<Vec<_>>();
    let count = |state: &str| {
        sessions
            .iter()
            .filter(|session| session["state"] == state)
            .count()
    };
    let (waiting, working) = (count("waiting").max(cards.len()), count("working"));
    for (state, head) in [
        ("waiting", "Needs you"),
        ("working", "Working"),
        ("idle", "Earlier"),
    ] {
        rows.push(json!({"head": head}));
        if state == "waiting" {
            rows.extend(cards.iter().map(|(card, name)| {
                let mut row = requests::line(card, DECIDE, name);
                row["of"] = json!({"agent": card["provider"]});
                row
            }));
        }
        rows.extend(
            sessions
                .iter()
                .filter(|session| session["state"] == state)
                .map(|session| session_row(session, now)),
        );
        if rows.last().is_some_and(|row| row["head"] == head) {
            rows.pop();
        }
    }
    let note = if waiting > 0 {
        Some(format!("{waiting} waiting"))
    } else {
        (working > 0).then(|| format!("{working} working"))
    };
    json!({"note": note, "empty": "No agent is doing anything", "rows": rows, "now": waiting + working > 0})
}

fn session_view(session: &Session, titles: bool, talk: Result<Value, String>, now: u64) -> Value {
    let shown = session.shown(titles);
    let mut rows = vec![session_row(&shown, now)];
    for (title, value) in [
        ("Folder", session.folder.as_deref()),
        ("Branch", session.branch.as_deref()),
        ("Model", session.model.as_deref()),
        ("Inside WSL", session.distro.as_deref()),
    ] {
        if let Some(value) = value {
            rows.push(json!({"title": title, "sub": value}));
        }
    }
    if let Some(tokens) = session.tokens.filter(|tokens| *tokens > 0) {
        rows.push(json!({"title": "Tokens", "sub": tokens.to_string()}));
    }
    if let Some(row) = rows[0].as_object_mut() {
        row.remove("open");
    }
    match talk {
        Ok(talk) => rows.extend(crate::transcript::rows(
            &talk["messages"],
            agent_name(session.provider),
        )),
        Err(why) => rows.push(json!({"text": why, "as": "quiet"})),
    }
    json!({"title": rows[0]["title"], "rows": rows, "again": 5000})
}

impl Coding {
    fn options(&self) -> Options {
        Options {
            claude: self.slate.lines("claude"),
            ollama: self.slate.setting("ollama"),
            zai: self.slate.setting("zai"),
            minimax: self.slate.setting("minimax"),
            minimax_china: self.slate.setting("minimax-china"),
        }
    }

    fn cards(&self) -> Vec<(Value, String)> {
        let latest = self.latest.lock().unwrap();
        self.gate.state()["requests"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|card| (card.clone(), named(card, &latest.sessions)))
            .collect()
    }

    fn show_sessions(&self) {
        let cards = self.cards();
        let latest = self.latest.lock().unwrap();
        let titles = self.slate.on("titles");
        let sessions = latest
            .sessions
            .iter()
            .map(|session| session.shown(titles))
            .collect::<Vec<_>>();
        self.slate.show(
            "sessions",
            sessions_view(&sessions, &cards, &latest.problems, now_ms()),
        );
    }

    fn show_limits(&self) {
        let cards = self.quotas.read(&self.options());
        self.slate.show(
            "limits",
            json!({
                "empty": "No plan limits yet. Sign in to an agent on the PC, or add a key in the settings",
                "rows": limits::rows(&cards, now_ms()),
                "buttons": [{"title": "Refresh", "icon": "refresh", "press": {"act": "refresh"}}],
            }),
        );
    }

    fn apply(&self, on: bool) -> Vec<String> {
        let left = self.left.lock().unwrap();
        if on && *left {
            return Vec::new();
        }
        self.gate.set(on, self.slate.on("reply"));
        self.switch.set(on);
        if !on {
            approvals::close(&self.slate.folder);
        }
        let problems = match std::env::current_exe() {
            Ok(exe) => approvals::apply(&self.slate.folder, &self.gate.places, &exe, on),
            Err(error) => vec![format!("The approval hooks were not changed: {error}")],
        };
        for problem in &problems {
            eprintln!("{problem}");
        }
        self.latest.lock().unwrap().problems.clone_from(&problems);
        problems
    }

    fn open(&self, with: &Value) -> Value {
        if let Some(id) = with["request"].as_u64() {
            let Some((card, blocks)) = self.gate.request(id) else {
                return requests::gone();
            };
            let provider = card["provider"].as_str().unwrap_or_default();
            return Sheet {
                card: &card,
                blocks: &blocks,
                always: &card["always"],
                act: DECIDE,
                name: &named(&card, &self.latest.lock().unwrap().sessions),
                deny_with_words: matches!(provider, "claude" | "codex")
                    || card["tool"] == "AskUserQuestion",
            }
            .view(now_ms());
        }
        let latest = self.latest.lock().unwrap();
        let id = with["session"].as_str().unwrap_or_default();
        let titles = self.slate.on("titles");
        match latest
            .sessions
            .iter()
            .find(|session| format!("{}:{}", session.provider, session.id) == id)
        {
            Some(session) => session_view(
                session,
                titles,
                sessions::messages(&latest.sessions, id, titles),
                now_ms(),
            ),
            None => json!({"rows": [{"text": "This session is no longer listed."}]}),
        }
    }

    fn press(&self, message: &Value) -> Result<Value, String> {
        if message["with"]["act"] == "refresh" {
            return self.quotas.refresh(self.options()).map(Value::from);
        }
        let said = self.gate.act(&requests::pressed(message)?)?;
        Ok(json!({"say": said, "close": true}))
    }

    fn check(&self) -> Result<String, String> {
        let problems = self.latest.lock().unwrap().problems.clone();
        if !problems.is_empty() {
            return Err(problems.join(". "));
        }
        let counted =
            sessions::counted(&Reader::default().read(&self.slate.lines("claude"), now_ms()));
        Ok(if self.slate.on("approvals") {
            format!(
                "{counted}. Agents ask on your devices; start a new agent session after switching this on"
            )
        } else {
            counted
        })
    }
}

struct Running(Arc<Coding>);

impl Mod for Running {
    fn asked(&self, what: &str, message: &Value) -> Result<Value, String> {
        let coding = &self.0;
        match what {
            "open" => Ok(coding.open(&message["with"])),
            "press" => coding.press(message),
            "check" => coding.check().map(Value::from),
            _ => Err(format!("Coding agents cannot {what}")),
        }
    }

    fn settings_changed(&self) {
        let coding = self.0.clone();
        thread::spawn(move || coding.apply(coding.slate.on("approvals")));
    }

    fn off(&self) -> Result<(), String> {
        *self.0.left.lock().unwrap() = true;
        let problems = self.0.apply(false);
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join(". "))
        }
    }
}

fn publisher(slate: Arc<Slate>) -> Changed {
    Box::new(move |cards| {
        let notices = cards
            .iter()
            .map(|card| requests::notice(MOD, card, DECIDE, &named(card, &[])))
            .collect::<Vec<_>>();
        slate.asking(&notices);
    })
}

pub fn start(slate: Arc<Slate>) -> Arc<dyn Mod> {
    if let Err(error) = std::fs::create_dir_all(&slate.folder) {
        eprintln!("{}: {error}", slate.folder.display());
    }
    let watching = slate.clone();
    let gate = Arc::new(Gate::new(
        slate.folder.clone(),
        Places::real(),
        Box::new(move || watching.shows(BANNERS)),
        publisher(slate.clone()),
    ));
    let coding = Arc::new(Coding {
        quotas: Arc::new(Quotas::new(slate.folder.clone())),
        switch: Arc::default(),
        latest: Mutex::default(),
        left: Mutex::default(),
        slate,
        gate,
    });
    let running = Arc::new(Running(coding.clone()));
    let waiting = coding.slate.clone();
    approvals::start(&coding.gate, &coding.switch, move || {
        waiting.wait_shown(&[BANNERS]);
    });
    running.settings_changed();
    let shown = coding.clone();
    thread::spawn(move || {
        let mut reader = Reader::default();
        let mut read = None::<Instant>;
        loop {
            shown.slate.wait_shown(&["sessions"]);
            if read.is_none_or(|read| read.elapsed() >= PACE) {
                let found = reader.read(&shown.slate.lines("claude"), now_ms());
                shown.latest.lock().unwrap().sessions = sessions::listed(found);
                read = Some(Instant::now());
            }
            shown.show_sessions();
            thread::sleep(Duration::from_secs(1));
        }
    });
    let limited = coding;
    thread::spawn(move || {
        loop {
            limited.slate.wait_shown(&["limits"]);
            limited.show_limits();
            thread::sleep(PACE);
        }
    });
    running
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_are_grouped_and_requests_come_first() {
        let now = 600_000;
        let sessions = [
            json!({"id": "claude:a", "provider": "claude", "project": "shop", "state": "working", "doing": "Using Bash", "at": now}),
            json!({"id": "codex:b", "provider": "codex", "state": "idle", "at": 0}),
        ];
        let card = json!({"id": 3, "session": "claude:a", "provider": "claude", "kind": "tool", "tool": "Bash", "preview": "ls", "folder": "C:\\work\\shop"});
        let cards = [(card.clone(), named(&card, &[]))];
        let view = sessions_view(&sessions, &cards, &[], now);
        assert_eq!(view["note"], "1 waiting");
        assert_eq!(view["now"], true);
        let rows = view["rows"].as_array().unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| row["head"]
                    .as_str()
                    .or_else(|| row["title"].as_str())
                    .unwrap())
                .collect::<Vec<_>>(),
            [
                "Needs you",
                "Wants to use Bash",
                "Working",
                "shop",
                "Earlier",
                "Codex"
            ]
        );
        assert_eq!(rows[1]["note"], "Claude Code, shop");
        assert_eq!(rows[3]["note"], "Claude Code, shop, now");
        assert_eq!(rows[3]["of"], json!({"agent": "claude"}));
        assert_eq!(rows[5]["note"], "Codex, 10 min ago");
        let quiet = sessions_view(&[], &[], &[], now);
        assert_eq!(quiet["rows"], json!([]));
        assert!(quiet["note"].is_null());
        assert_eq!(quiet["now"], false);
    }

    #[test]
    fn a_session_says_why_its_words_are_not_shown() {
        let mut session = Session::default();
        session.provider = "codex";
        session.id = "a".into();
        session.folder = Some(r"C:\work\shop".into());
        let view = session_view(&session, false, Err("Chat text stays on the PC".into()), 0);
        assert_eq!(view["title"], "shop");
        assert_eq!(
            view["rows"][1],
            json!({"title": "Folder", "sub": r"C:\work\shop"})
        );
        assert_eq!(view["rows"][2]["text"], "Chat text stays on the PC");
    }
}
