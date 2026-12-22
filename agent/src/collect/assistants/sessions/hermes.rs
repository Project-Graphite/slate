use super::files::{self, Cache, millis};
use super::home::Home;
use super::{Session, State, sqlite, text};
use serde_json::Value;
use std::path::PathBuf;

const DAY: u64 = 24 * 3_600_000;

fn sql(cutoff: u64) -> String {
    format!(
        "SELECT s.id, s.model, s.cwd, s.started_at, s.last_activity_at, s.title,
            COALESCE(s.input_tokens, 0) + COALESCE(s.output_tokens, 0),
            EXISTS (SELECT 1 FROM session_admissions a
                WHERE a.target_session_id = s.id AND a.status IN ('queued', 'started'))
        FROM sessions s
        WHERE s.hidden = 0 AND s.archived = 0 AND s.message_count > 0 AND s.parent_session_id IS NULL
            AND s.source NOT IN ('cron','kanban','subagent','webhook','push','tool','one-shot','oneshot')
            AND COALESCE(s.last_activity_at, s.started_at) >= {}
        ORDER BY COALESCE(s.last_activity_at, s.started_at) DESC LIMIT 20",
        cutoff / 1_000
    )
}

fn session(row: &[Value]) -> Option<Session> {
    let [id, model, folder, started, last, title, tokens, running] = row else {
        return None;
    };
    let started = millis(started);
    Some(Session {
        provider: "hermes",
        id: text(id)?,
        title: text(title),
        folder: text(folder),
        model: text(model),
        state: if running.as_i64() == Some(1) {
            State::Working
        } else {
            State::Idle
        },
        at: millis(last).or(started)?,
        since: started,
        tokens: tokens.as_u64(),
        ..Session::default()
    })
}

pub fn root(home: &Home) -> PathBuf {
    home.env("HERMES_HOME").unwrap_or_else(|| {
        let local = home.local.join("hermes");
        if local.is_dir() {
            local
        } else {
            home.path.join(".hermes")
        }
    })
}

pub fn read(_cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let root = root(home);
    let mut databases = vec![root.join("state.db")];
    databases.extend(
        files::entries(&root.join("profiles"))
            .iter()
            .map(|profile| profile.join("state.db")),
    );
    databases
        .iter()
        .filter(|database| database.is_file())
        .filter_map(|database| {
            sqlite::rows(database, &sql(now.saturating_sub(DAY)))
                .map_err(|error| crate::log::write(&format!("Hermes sessions: {error}")))
                .ok()
        })
        .flatten()
        .filter_map(|row| session(&row))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_row_with_a_queued_turn_is_working() {
        let row = [
            json!("h1"),
            json!("m"),
            json!("/w/h"),
            json!(100.5),
            json!(200.0),
            json!("T"),
            json!(7),
            json!(1),
        ];
        let found = session(&row).unwrap();
        assert_eq!(
            (found.state, found.at, found.tokens),
            (State::Working, 200_000, Some(7))
        );
    }

    #[test]
    fn windows_sqlite_reads_a_database_and_says_why_it_cannot() {
        let folder = files::made_up::Folder::new("hermes");
        let empty = folder.write("state.db", "");
        assert_eq!(
            sqlite::rows(&empty, "SELECT 1, 'a', NULL, 2.5").unwrap(),
            [[json!(1), json!("a"), Value::Null, json!(2.5)]]
        );
        assert!(
            sqlite::rows(&empty, "SELECT * FROM sessions")
                .unwrap_err()
                .contains("sessions")
        );
    }
}
