use super::engine::{Outcome, agent};
use super::{claude, key, remote};
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use std::path::PathBuf;

pub static ACCOUNTS: Service = Service {
    id: "limits",
    name: "Plan limits",
    about: "Limits that need a key or another folder",
    group: "AI agents",
    help: "Claude, Codex, Antigravity, Grok, Vibe and Command Code are found by themselves. CodexBar, if installed, adds Cursor, Copilot and more. Add the others here. An empty key uses the provider's usual environment variable.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "provider",
            title: "Provider",
            ask: Ask::Pick(providers),
            needed: true,
        },
        Field {
            key: "name",
            title: "Label",
            ask: Ask::Text("Work"),
            needed: false,
        },
        Field {
            key: "folder",
            title: "Claude config folder",
            ask: Ask::Text(r"C:\Users\you\.claude-work"),
            needed: false,
        },
        Field {
            key: "key",
            title: "API key",
            ask: Ask::Secret("Ollama, Z.ai and MiniMax only"),
            needed: false,
        },
    ],
    topics: &["quotas"],
    check,
};

pub static OPTIONS: Service = Service {
    id: "limit-sources",
    name: "Plan limit sources",
    about: "Extra places Slate may look",
    group: "AI agents",
    help: "Everything here is off until you switch it on.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "codex",
            title: "Ask the Codex program for live limits",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "wsl",
            title: "Use a Claude sign-in inside WSL when Windows has none",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "spend",
            title: "Show the 30 day spend CodexBar estimates",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &["quotas"],
    check: |_| Ok("Saved".to_owned()),
};

fn providers() -> Vec<(String, String)> {
    [
        ("claude", "Another Claude account"),
        ("ollama", "Ollama Cloud"),
        ("zai", "Z.ai"),
        ("minimax", "MiniMax"),
        ("minimax-china", "MiniMax, China"),
        ("cline", "Cline"),
    ]
    .map(|(id, name)| (id.to_owned(), name.to_owned()))
    .to_vec()
}

fn check(account: &Account) -> Result<String, String> {
    let now = now_ms();
    let found = match account.text("provider") {
        "claude" => {
            claude::sign_in(&PathBuf::from(account.text("folder")), now)?
                .ok_or("That folder has no Claude Code sign-in")?;
            return Ok("Found the Claude sign-in".to_owned());
        }
        "cline" => {
            super::cline_file(now)?.ok_or("Sign in to Cline on this PC")?;
            return Ok("Found the Cline sign-in".to_owned());
        }
        provider => {
            let key = key(account).ok_or("Fill in the API key")?;
            match provider {
                "ollama" => remote::ollama(&agent(), remote::OLLAMA, &key, now),
                "zai" => remote::zai(&agent(), remote::ZAI, &key, now),
                "minimax" => remote::minimax(&agent(), &remote::MINIMAX, &key, now),
                _ => remote::minimax(&agent(), &remote::MINIMAX_CHINA, &key, now),
            }
        }
    };
    match found {
        Outcome::Read(_) => Ok("The key works and the limits were read".to_owned()),
        Outcome::Limited(_) => Err("The provider asks to wait before checking again".to_owned()),
        Outcome::Refused(why)
        | Outcome::Offline(why)
        | Outcome::Unrecognized(why)
        | Outcome::Failed(why) => Err(why),
    }
}
