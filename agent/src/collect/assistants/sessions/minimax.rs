use super::files::{self, Cache, millis, parsed};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};

fn stamp(last: &mut Option<u64>, line: &str) {
    *last = parsed(line)
        .and_then(|record| millis(&record["message"]["timestamp"]))
        .or(*last);
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let sessions = home.path.join(r".minimax\v2\sessions");
    let logs = cache.listed(&sessions, now, WINDOW, || {
        files::under(&sessions, 4)
            .iter()
            .flat_map(|folder| [folder.join("messages.jsonl"), folder.join("manifest.json")])
            .collect()
    });
    let mut folders = logs
        .iter()
        .filter_map(|path| path.parent())
        .collect::<Vec<_>>();
    folders.dedup();
    folders
        .into_iter()
        .filter_map(|folder| {
            let manifest = files::json(&folder.join("manifest.json"))?;
            let at = cache
                .follow(&folder.join("messages.jsonl"), stamp)
                .flatten()
                .or_else(|| millis(&manifest["updatedAtMs"]))
                .filter(|at| now.saturating_sub(*at) <= WINDOW)?;
            let call = files::json(&folder.join("llm-call.json")).unwrap_or_default();
            let session = Session {
                provider: "minimax",
                id: text(&manifest["sessionId"]).unwrap_or_else(|| files::name(folder).to_owned()),
                title: text(&manifest["title"]).or_else(|| text(&manifest["name"])),
                folder: text(&manifest["cwd"]),
                model: text(&call["model"]),
                state: State::Working,
                at,
                since: millis(&manifest["createdAtMs"]),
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
    fn the_last_message_sets_the_time() {
        let folder = Folder::new("minimax");
        let now = now_ms();
        folder.write(
            r".minimax\v2\sessions\2026\12\22\m1\manifest.json",
            r#"{"sessionId":"m1","title":"T","createdAtMs":1}"#,
        );
        folder.write(
            r".minimax\v2\sessions\2026\12\22\m1\messages.jsonl",
            &format!("{{\"message\":{{\"timestamp\":{}}}}}\n", now - BUSY - 1_000),
        );
        let found = read(&mut Cache::default(), &Home::made_up(&folder.0), now);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].id.as_str(), found[0].state), ("m1", State::Idle));
    }
}
