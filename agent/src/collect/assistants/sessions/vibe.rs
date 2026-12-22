use super::files::{self, Cache, millis};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};
use serde_json::Value;

fn session(id: &str, summary: &Value, meta: &Value, live: bool, written: u64) -> Session {
    let entry = &summary["entry"]["session"];
    let extra = &summary["entry"]["metadata"];
    let running = matches!(entry["status"]["type"].as_str(), None | Some("running"));
    Session {
        provider: "vibe",
        id: id.to_owned(),
        title: text(&entry["title"]).or_else(|| text(&meta["title"])),
        folder: text(&extra["cwd"]).or_else(|| text(&meta["environment"]["working_directory"])),
        branch: text(&meta["git_branch"]),
        model: text(&extra["active_model"]).or_else(|| text(&meta["config"]["active_model"])),
        state: if live && running {
            State::Working
        } else {
            State::Idle
        },
        at: millis(&entry["updatedAt"])
            .or_else(|| millis(&meta["end_time"]))
            .unwrap_or(written),
        since: millis(&entry["createdAt"]).or_else(|| millis(&meta["start_time"])),
        tokens: entry["tokenUsage"]["totalTokens"].as_u64(),
        ..Session::default()
    }
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let logs = home.or("VIBE_HOME", ".vibe").join(r"logs\session");
    let unified = logs.join("unified");
    let summaries = cache.listed(&unified, now, WINDOW, || {
        files::entries(&unified)
            .iter()
            .filter(|folder| !files::name(folder).starts_with("child-"))
            .map(|folder| {
                let summary = folder.join("listing-summary.json");
                if summary.is_file() {
                    summary
                } else {
                    folder.join("meta.json")
                }
            })
            .collect()
    });
    if summaries.is_empty() {
        return Vec::new();
    }
    let locks = files::entries(&logs.join("active"))
        .iter()
        .filter_map(|lock| files::json(lock))
        .filter(|lock| {
            lock["process_id"]
                .as_u64()
                .is_some_and(|pid| home.alive(pid, None))
        })
        .filter_map(|lock| text(&lock["session_id"]))
        .collect::<Vec<_>>();
    summaries
        .iter()
        .filter_map(|path| {
            let written = files::fresh(path, now, WINDOW)?.at;
            let folder = path.parent()?;
            let id = files::name(folder);
            let load = |name: &str| files::json(&folder.join(name)).unwrap_or_default();
            let session = session(
                id,
                &load("listing-summary.json"),
                &load("meta.json"),
                locks.iter().any(|lock| lock == id),
                written,
            );
            Some(session.quiet_after(now, BUSY))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_summary_with_a_live_lock_is_working() {
        let summary = json!({"entry": {"session": {"title": "T", "updatedAt": 9_000, "status": {"type": "running"},
            "tokenUsage": {"totalTokens": 12}}, "metadata": {"cwd": "/w/v", "active_model": "devstral"}}});
        let found = session("v1", &summary, &Value::Null, true, 0);
        assert_eq!((found.state, found.tokens), (State::Working, Some(12)));
        assert_eq!(found.model.as_deref(), Some("devstral"));
        assert_eq!(
            session("v1", &summary, &Value::Null, false, 0).state,
            State::Idle
        );
    }
}
