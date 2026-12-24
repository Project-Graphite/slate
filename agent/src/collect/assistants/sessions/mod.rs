mod antigravity;
mod claude;
mod cline;
mod codex;
mod commandcode;
mod copilot;
mod cursor;
pub mod files;
mod grok;
mod hermes;
mod home;
mod minimax;
pub mod opencode;
mod pi;
pub mod sqlite;
mod vibe;
mod workbuddy;
mod zcode;

use crate::collect::transcript;
use crate::config::Config;
use crate::hub::Hub;
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use files::Cache;
use home::Home;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WINDOW: u64 = 3 * 3_600_000;
const BUSY: u64 = 180_000;
const EACH: usize = 20;
const SHOWN: usize = 60;
const WORDS: usize = 160;
const TITLE: usize = 120;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Working,
    Waiting,
}

#[derive(Clone, Debug, Default)]
pub struct Session {
    provider: &'static str,
    id: String,
    title: Option<String>,
    folder: Option<String>,
    branch: Option<String>,
    model: Option<String>,
    state: State,
    tool: Option<String>,
    waiting: Option<String>,
    words: Option<String>,
    at: u64,
    since: Option<u64>,
    tokens: Option<u64>,
    distro: Option<String>,
    transcript: Option<PathBuf>,
}

impl Session {
    fn quiet_after(mut self, now: u64, patience: u64) -> Self {
        if self.state == State::Working && now.saturating_sub(self.at) > patience {
            self.state = State::Idle;
        }
        self
    }

    fn shown(&self, titles: bool) -> Value {
        let private = |text: &Option<String>, limit| {
            text.as_deref()
                .filter(|_| titles)
                .and_then(|text| clipped(text, limit))
        };
        let using = self
            .tool
            .as_deref()
            .filter(|_| self.state != State::Idle)
            .and_then(|tool| clipped(tool, 60))
            .map(|tool| format!("Using {tool}"));
        let using = self
            .waiting
            .as_deref()
            .filter(|_| self.state == State::Waiting)
            .and_then(|reason| clipped(reason, 60))
            .map(|reason| format!("Waiting: {reason}"))
            .or(using);
        json!({
            "id": format!("{}:{}", self.provider, self.id),
            "provider": self.provider,
            "title": private(&self.title, TITLE),
            "project": self.folder.as_deref().and_then(base),
            "folder": self.folder,
            "branch": self.branch,
            "model": self.model,
            "state": match self.state {
                State::Working => "working",
                State::Waiting => "waiting",
                State::Idle => "idle",
            },
            "doing": using.or_else(|| private(&self.words, WORDS)),
            "at": self.at,
            "since": self.since.filter(|_| self.state == State::Working),
            "tokens": self.tokens.filter(|tokens| *tokens > 0),
            "where": self.distro,
        })
    }
}

fn base(path: &str) -> Option<&str> {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
}

fn clipped(text: &str, limit: usize) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut shown = line.chars().take(limit).collect::<String>();
    if shown.len() < line.len() {
        shown.push('…');
    }
    (!shown.is_empty()).then_some(shown)
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

struct Provider {
    name: &'static str,
    read: fn(&mut Cache, &Home, u64) -> Vec<Session>,
}

const PROVIDERS: [Provider; 16] = [
    Provider {
        name: "Claude Code",
        read: claude::read,
    },
    Provider {
        name: "Codex",
        read: codex::read,
    },
    Provider {
        name: "Antigravity",
        read: antigravity::read,
    },
    Provider {
        name: "Grok",
        read: grok::read,
    },
    Provider {
        name: "Cursor",
        read: cursor::read,
    },
    Provider {
        name: "OpenCode",
        read: opencode::read,
    },
    Provider {
        name: "Copilot CLI",
        read: copilot::read,
    },
    Provider {
        name: "Pi",
        read: pi::read,
    },
    Provider {
        name: "Gentle Shell",
        read: pi::read_gentle,
    },
    Provider {
        name: "WorkBuddy",
        read: workbuddy::read,
    },
    Provider {
        name: "Vibe",
        read: vibe::read,
    },
    Provider {
        name: "Zcode",
        read: zcode::read,
    },
    Provider {
        name: "MiniMax Code",
        read: minimax::read,
    },
    Provider {
        name: "Command Code",
        read: commandcode::read,
    },
    Provider {
        name: "Hermes",
        read: hermes::read,
    },
    Provider {
        name: "Cline",
        read: cline::read,
    },
];

const IN_WSL: [&str; 3] = ["Claude Code", "Cursor", "OpenCode"];

#[derive(Default)]
struct Reader {
    cache: Cache,
    wsl: home::Distros,
}

impl Reader {
    fn read(&mut self, account: Option<&Account>, now: u64) -> Vec<(&'static str, Vec<Session>)> {
        let native = Home::native(
            account
                .map(|account| account.lines("claude"))
                .unwrap_or_default(),
        );
        let distros = if account.is_some_and(|account| account.on("wsl")) {
            self.wsl.homes()
        } else {
            Vec::new()
        };
        let found = PROVIDERS
            .iter()
            .map(|provider| {
                let inside = distros.iter().filter(|_| IN_WSL.contains(&provider.name));
                let mut sessions = std::iter::once(&native)
                    .chain(inside)
                    .flat_map(|home| {
                        let mut sessions = (provider.read)(&mut self.cache, home, now);
                        for session in &mut sessions {
                            session.distro.clone_from(&home.distro);
                        }
                        sessions
                    })
                    .collect::<Vec<_>>();
                newest_first(&mut sessions);
                sessions.truncate(EACH);
                (provider.name, sessions)
            })
            .collect();
        self.cache.forget_unused();
        found
    }
}

fn newest_first(sessions: &mut [Session]) {
    sessions.sort_by_key(|session| (session.state == State::Idle, Reverse(session.at)));
}

fn published(found: Vec<(&'static str, Vec<Session>)>, titles: bool) -> Value {
    let mut all = found
        .into_iter()
        .flat_map(|(_, sessions)| sessions)
        .collect::<Vec<_>>();
    newest_first(&mut all);
    all.truncate(SHOWN);
    all.sort_by_key(|session| Reverse(session.at));
    let mut seen = std::collections::HashSet::new();
    all.retain(|session| seen.insert((session.provider, session.id.clone())));
    json!({"sessions": all.iter().map(|session| session.shown(titles)).collect::<Vec<_>>()})
}

type Latest = Arc<Mutex<Vec<Session>>>;

fn run(hub: &Hub, config: &Config, latest: &Latest) -> ! {
    let mut reader = Reader::default();
    hub.collect("sessions", Duration::from_secs(3), move || {
        let account = config.account(SERVICE.id);
        let titles = account.as_ref().is_some_and(|account| account.on("titles"));
        let found = reader.read(account.as_ref(), now_ms());
        *latest.lock().unwrap() = found
            .iter()
            .flat_map(|(_, sessions)| sessions.clone())
            .collect();
        Some(published(found, titles))
    })
}

fn messages(found: &[Session], id: &str, titles: bool) -> Result<Value, String> {
    if !titles {
        return Err("Chat text stays on the PC. To read it here, switch on Show chat titles and last words under Agent sessions".to_owned());
    }
    let session = found
        .iter()
        .find(|session| format!("{}:{}", session.provider, session.id) == id)
        .ok_or("That session is no longer listed")?;
    let path = session.transcript.as_ref().and_then(|path| path.to_str());
    Ok(json!({"messages": transcript::recent(path, &json!(session.words))}))
}

fn check(account: &Account) -> Result<String, String> {
    let counts = Reader::default()
        .read(Some(account), now_ms())
        .into_iter()
        .filter(|(_, sessions)| !sessions.is_empty())
        .map(|(name, sessions)| format!("{name} {}", sessions.len()))
        .collect::<Vec<_>>();
    Ok(if counts.is_empty() {
        "No agent has a recent session".to_owned()
    } else {
        format!("Recent sessions: {}", counts.join(", "))
    })
}

static SERVICE: Service = Service {
    id: "agent-sessions",
    name: "Agent sessions",
    about: "Coding agent sessions read straight from their own files",
    group: "Assistants",
    help: "Slate reads the sessions of the last few hours, only while a device shows them. Chat titles and last words stay on this PC unless you switch them on",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "titles",
            title: "Show chat titles and last words",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "wsl",
            title: "Also read sessions inside running WSL",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "claude",
            title: "Other Claude Code folders",
            ask: Ask::Lines("One folder per line, for a second account"),
            needed: false,
        },
    ],
    topics: &["sessions"],
    check,
};

pub fn found() -> bool {
    found_in(&Home::native(Vec::new()))
}

fn found_in(home: &Home) -> bool {
    [
        home.or("CLAUDE_CONFIG_DIR", ".claude"),
        home.or("CODEX_HOME", ".codex"),
        home.or("COPILOT_HOME", ".copilot"),
        home.or("GROK_HOME", ".grok"),
        home.or("VIBE_HOME", ".vibe"),
        home.or("CLINE_DIR", ".cline"),
        home.or("PI_CODING_AGENT_DIR", r".pi\agent"),
        home.path.join(r".gemini\antigravity"),
        home.path.join(r".gemini\antigravity-cli"),
        home.path.join(".cursor"),
        home.path.join(".commandcode"),
        home.path.join(r".minimax\v2"),
        home.path.join(".workbuddy"),
        home.path.join(".zcode"),
        home.path.join(".gentle-shell"),
        home.path.join(r".local\share\opencode"),
        hermes::root(home),
    ]
    .iter()
    .any(|folder| folder.is_dir())
}

pub fn hermes_home() -> std::path::PathBuf {
    hermes::root(&Home::native(Vec::new()))
}

pub fn running(pid: u64) -> bool {
    Home::native(Vec::new()).alive(pid, None)
}

pub fn register(registry: &mut Registry) {
    registry.service(&SERVICE);
    let latest = Latest::default();
    let config: Arc<Config> = registry.config.clone();
    let found = latest.clone();
    registry.topic("sessions", move |hub| run(&hub, &config, &found));
    let config: Arc<Config> = registry.config.clone();
    registry.family("sessions", &[], move |message| {
        messages(
            &latest.lock().unwrap(),
            message["session"].as_str().unwrap_or_default(),
            config
                .account(SERVICE.id)
                .is_some_and(|account| account.on("titles")),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_words_stay_private_until_switched_on() {
        let session = Session {
            provider: "codex",
            id: "a".into(),
            title: Some("Secret plan".into()),
            words: Some("the words".into()),
            folder: Some(r"C:\work\shop\".into()),
            state: State::Working,
            ..Session::default()
        };
        let hidden = session.shown(false);
        assert_eq!(hidden["id"], "codex:a");
        assert_eq!(hidden["project"], "shop");
        assert!(hidden["title"].is_null() && hidden["doing"].is_null());
        assert_eq!(session.shown(true)["title"], "Secret plan");
        assert_eq!(session.shown(true)["doing"], "the words");
    }

    #[test]
    fn a_waiting_session_says_what_it_waits_for() {
        let session = Session {
            state: State::Waiting,
            tool: Some("Bash".into()),
            waiting: Some("permission prompt".into()),
            ..Session::default()
        };
        assert_eq!(session.shown(false)["doing"], "Waiting: permission prompt");
    }

    #[test]
    fn chat_text_is_read_only_when_titles_are_shown() {
        let sessions = [Session {
            provider: "codex",
            id: "a".into(),
            words: Some("the words".into()),
            ..Session::default()
        }];
        assert!(messages(&sessions, "codex:a", false).is_err());
        assert!(messages(&sessions, "codex:b", true).is_err());
        assert_eq!(
            messages(&sessions, "codex:a", true).unwrap()["messages"][0]["text"],
            "the words"
        );
    }

    #[test]
    fn a_silent_working_session_turns_idle() {
        let session = Session {
            state: State::Working,
            at: 1_000,
            ..Session::default()
        };
        assert_eq!(
            session.clone().quiet_after(2_000, BUSY).state,
            State::Working
        );
        assert_eq!(session.quiet_after(BUSY + 2_000, BUSY).state, State::Idle);
    }

    #[test]
    #[ignore = "reads this PC's sessions"]
    fn show_the_sessions() {
        for (name, sessions) in Reader::default().read(None, now_ms()) {
            let states = sessions
                .iter()
                .map(|session| (session.state, session.model.clone(), session.tokens))
                .collect::<Vec<_>>();
            println!("{name}: {states:?}");
        }
    }
}

#[cfg(test)]
mod found_tests {
    use super::*;

    #[test]
    fn any_coding_agent_on_this_pc_counts() {
        let folder = std::env::temp_dir().join(format!("slate-found-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let home = Home::made_up(&folder);
        assert!(!found_in(&home));
        std::fs::create_dir_all(folder.join(".codex")).unwrap();
        assert!(found_in(&home));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
