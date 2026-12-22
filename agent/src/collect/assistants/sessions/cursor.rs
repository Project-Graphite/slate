use super::files::{self, Cache, parsed};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Default)]
struct Chat {
    role: Option<String>,
    first: Option<String>,
    words: Option<String>,
}

fn line(chat: &mut Chat, line: &str) {
    let Some(record) = parsed(line) else { return };
    let Some(role) = text(&record["role"]) else {
        return;
    };
    let said = record["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|block| text(&block["text"]));
    if role == "user" && chat.first.is_none() {
        chat.first = said.as_deref().map(asked);
    } else if role == "assistant" {
        chat.words = said.or_else(|| chat.words.take());
    }
    chat.role = Some(role);
}

fn asked(text: &str) -> String {
    text.split_once("<user_query>")
        .and_then(|(_, rest)| rest.split_once("</user_query>"))
        .map_or(text, |(query, _)| query)
        .trim()
        .to_owned()
}

fn slug(path: &str) -> String {
    path.replace('\\', "/")
        .trim_matches('/')
        .replace('/', "-")
        .replace(':', "")
        .to_lowercase()
}

fn folder_of(uri: &str) -> Option<String> {
    let path = match uri.strip_prefix("file://") {
        Some(path) => path,
        None => {
            let remote = uri.strip_prefix("vscode-remote://")?;
            &remote[remote.find('/')?..]
        }
    };
    let mut bytes = Vec::new();
    let mut rest = path.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let escaped = (first == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match escaped {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            None => {
                bytes.push(first);
                rest = after;
            }
        }
    }
    let path = String::from_utf8(bytes).ok()?;
    let drive = path
        .strip_prefix('/')
        .filter(|rest| rest.get(1..2) == Some(":"));
    Some(drive.map_or_else(|| path.clone(), str::to_owned))
}

fn workspaces(storage: &Path) -> HashMap<String, String> {
    files::entries(storage)
        .iter()
        .filter_map(|folder| files::json(&folder.join("workspace.json")))
        .filter_map(|workspace| folder_of(workspace["folder"].as_str()?))
        .map(|folder| (slug(&folder), folder))
        .collect()
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let projects = home.path.join(r".cursor\projects");
    let transcripts = cache.listed(&projects, now, WINDOW, || {
        files::entries(&projects)
            .iter()
            .flat_map(|project| files::under(&project.join("agent-transcripts"), 2))
            .filter(|path| path.extension().is_some_and(|kind| kind == "jsonl"))
            .collect()
    });
    if transcripts.is_empty() {
        return Vec::new();
    }
    let folders = workspaces(&home.roaming.join(r"Cursor\User\workspaceStorage"));
    transcripts
        .iter()
        .filter_map(|path| {
            let written = files::fresh(path, now, WINDOW)?.at;
            let chat = cache.follow(path, line)?;
            let project = files::name(path.ancestors().nth(3)?);
            let folder = folders.get(&project.to_lowercase()).cloned().or_else(|| {
                project
                    .rsplit('-')
                    .find(|part| {
                        !part.is_empty() && !part.bytes().all(|byte| byte.is_ascii_digit())
                    })
                    .map(str::to_owned)
            });
            let session = Session {
                provider: "cursor",
                id: files::name(path.parent()?).to_owned(),
                title: chat.first,
                folder,
                state: if chat.role.as_deref() == Some("assistant") {
                    State::Idle
                } else {
                    State::Working
                },
                words: chat.words,
                at: written,
                ..Session::default()
            };
            Some(session.quiet_after(now, BUSY))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use crate::server::now_ms;

    #[test]
    fn the_project_comes_from_the_workspace_and_the_last_speaker_sets_the_state() {
        let folder = Folder::new("cursor");
        folder.write(
            r".cursor\projects\c-work-my-app\agent-transcripts\k1\k1.jsonl",
            "{\"role\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"<user_query>add tests</user_query>\"}]}}\n",
        );
        folder.write(
            r"roaming\Cursor\User\workspaceStorage\h\workspace.json",
            r#"{"folder":"file:///c%3A/work/my-app"}"#,
        );
        let found = read(&mut Cache::default(), &Home::made_up(&folder.0), now_ms());
        assert_eq!(found[0].state, State::Working);
        assert_eq!(found[0].folder.as_deref(), Some("c:/work/my-app"));
        assert_eq!(found[0].title.as_deref(), Some("add tests"));
        assert_eq!(
            folder_of("vscode-remote://wsl%2Bx/home/a"),
            Some("/home/a".to_owned())
        );
    }
}
