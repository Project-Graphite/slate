use super::files::{self, Cache, millis};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};
use serde_json::Value;

fn session(record: &Value, running: bool, written: u64) -> Option<Session> {
    let usage = &record["metadata"]["usage"];
    let status = record["status"].as_str().unwrap_or_default().to_lowercase();
    let over = matches!(
        status.as_str(),
        "completed" | "failed" | "error" | "cancelled" | "stopping" | "idle"
    );
    Some(Session {
        provider: "cline",
        id: text(&record["session_id"])?,
        title: text(&record["metadata"]["title"]),
        folder: text(&record["cwd"]),
        model: text(&record["model"]),
        state: if running && !over {
            State::Working
        } else {
            State::Idle
        },
        at: written,
        since: millis(&record["started_at"]),
        tokens: Some(
            ["inputTokens", "outputTokens"]
                .iter()
                .filter_map(|key| usage[key].as_u64())
                .sum(),
        ),
        ..Session::default()
    })
}

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let sessions = home.env("CLINE_SESSION_DATA_DIR").unwrap_or_else(|| {
        home.env("CLINE_DATA_DIR")
            .unwrap_or_else(|| home.or("CLINE_DIR", ".cline").join("data"))
            .join("sessions")
    });
    let records = cache.listed(&sessions, now, WINDOW, || {
        files::entries(&sessions)
            .iter()
            .map(|folder| folder.join(format!("{}.json", files::name(folder))))
            .collect()
    });
    records
        .iter()
        .filter_map(|path| {
            let written = files::fresh(path, now, WINDOW)?.at;
            let record = files::json(path)?;
            let running = record["pid"]
                .as_u64()
                .is_none_or(|pid| home.alive(pid, None));
            let messages = files::stamp(&path.with_extension("messages.json"))
                .map_or(written, |stamp| stamp.at.max(written));
            Some(session(&record, running, messages)?.quiet_after(now, BUSY))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_finished_record_or_a_gone_process_is_idle() {
        let record = json!({"session_id": "c_1", "status": "running", "cwd": "/w",
            "metadata": {"usage": {"inputTokens": 4, "outputTokens": 1}}});
        let found = session(&record, true, 1).unwrap();
        assert_eq!((found.state, found.tokens), (State::Working, Some(5)));
        assert_eq!(session(&record, false, 1).unwrap().state, State::Idle);
        let done = json!({"session_id": "c_1", "status": "Completed"});
        assert_eq!(session(&done, true, 1).unwrap().state, State::Idle);
    }
}
