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

use crate::transcript;
use files::Cache;
use home::Home;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::path::PathBuf;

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
    pub provider: &'static str,
    pub id: String,
    pub title: Option<String>,
    pub folder: Option<String>,
    pub branch: Option<String>,
    pub model: Option<String>,
    pub state: State,
    tool: Option<String>,
    waiting: Option<String>,
    words: Option<String>,
    pub at: u64,
    since: Option<u64>,
    pub tokens: Option<u64>,
    pub distro: Option<String>,
    transcript: Option<PathBuf>,
}

impl Session {
    fn quiet_after(mut self, now: u64, patience: u64) -> Self {
        if self.state == State::Working && now.saturating_sub(self.at) > patience {
            self.state = State::Idle;
        }
        self
    }

    pub fn shown(&self, titles: bool) -> Value {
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
pub struct Reader {
    cache: Cache,
    wsl: home::Distros,
}

impl Reader {
    pub fn read(&mut self, claude: &[String], now: u64) -> Vec<(&'static str, Vec<Session>)> {
        let native = Home::native(claude);
        let distros = self.wsl.homes();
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

pub fn listed(found: Vec<(&'static str, Vec<Session>)>) -> Vec<Session> {
    let mut all = found
        .into_iter()
        .flat_map(|(_, sessions)| sessions)
        .collect::<Vec<_>>();
    newest_first(&mut all);
    all.truncate(SHOWN);
    all.sort_by_key(|session| Reverse(session.at));
    let mut seen = std::collections::HashSet::new();
    all.retain(|session| seen.insert((session.provider, session.id.clone())));
    all
}

pub fn messages(found: &[Session], id: &str, titles: bool) -> Result<Value, String> {
    if !titles {
        return Err("Chat text stays on the PC. To read it here, switch on Show chat titles and last words in the settings of Coding agents".to_owned());
    }
    let session = found
        .iter()
        .find(|session| format!("{}:{}", session.provider, session.id) == id)
        .ok_or("That session is no longer listed")?;
    let path = session.transcript.as_ref().and_then(|path| path.to_str());
    Ok(json!({"messages": transcript::recent(path, &json!(session.words))}))
}

pub fn counted(found: &[(&'static str, Vec<Session>)]) -> String {
    let counts = found
        .iter()
        .filter(|(_, sessions)| !sessions.is_empty())
        .map(|(name, sessions)| format!("{name} {}", sessions.len()))
        .collect::<Vec<_>>();
    if counts.is_empty() {
        "No agent has a recent session".to_owned()
    } else {
        format!("Recent sessions: {}", counts.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::now_ms;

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
        for (name, sessions) in Reader::default().read(&[], now_ms()) {
            let states = sessions
                .iter()
                .map(|session| (session.state, session.model.clone(), session.tokens))
                .collect::<Vec<_>>();
            println!("{name}: {states:?}");
        }
    }
}
