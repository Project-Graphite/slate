use super::files::{self, Cache, millis};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};
use serde_json::Value;

fn session(id: &str, meta: &Value) -> Option<Session> {
    let finished = matches!(
        meta["status"].as_str(),
        Some("completed" | "failed" | "stopped" | "cancelled")
    );
    Some(Session {
        provider: "zcode",
        id: id.to_owned(),
        title: text(&meta["description"]),
        folder: text(&meta["cwd"]).or_else(|| text(&meta["workspaceRoot"])),
        model: text(&meta["model"]),
        state: if finished {
            State::Idle
        } else {
            State::Working
        },
        at: millis(&meta["updatedAt"]).or_else(|| millis(&meta["completedAt"]))?,
        since: millis(&meta["createdAt"]),
        tokens: meta["totalTokens"].as_u64(),
        ..Session::default()
    })
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let agents = home.path.join(r".zcode\cli\agents");
    let metadata = cache.listed(&agents, now, WINDOW, || {
        files::entries(&agents)
            .iter()
            .flat_map(|session| {
                let mut found = vec![session.join("metadata.json")];
                found.extend(
                    files::entries(session)
                        .iter()
                        .map(|folder| folder.join("metadata.json")),
                );
                found
            })
            .collect()
    });
    metadata
        .iter()
        .filter_map(|path| {
            files::fresh(path, now, WINDOW)?;
            let meta = files::json(path)?;
            let id = path
                .strip_prefix(&agents)
                .ok()?
                .components()
                .next()?
                .as_os_str()
                .to_str()?;
            if meta["parentSessionId"]
                .as_str()
                .is_some_and(|parent| parent != id)
            {
                return None;
            }
            Some(session(id, &meta)?.quiet_after(now, BUSY))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use crate::server::now_ms;

    #[test]
    fn a_subagent_is_not_a_session() {
        let folder = Folder::new("zcode");
        let now = now_ms();
        folder.write(
            r".zcode\cli\agents\sess_1\a\metadata.json",
            &format!(r#"{{"cwd":"/w/z","updatedAt":{now},"status":"running","totalTokens":8}}"#),
        );
        folder.write(
            r".zcode\cli\agents\sess_1\b\metadata.json",
            &format!(r#"{{"parentSessionId":"sess_9","updatedAt":{now}}}"#),
        );
        let found = read(&mut Cache::default(), &Home::made_up(&folder.0), now);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].state, found[0].tokens), (State::Working, Some(8)));
    }
}
