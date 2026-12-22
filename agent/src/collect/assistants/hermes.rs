use super::sessions::{self, sqlite};
use crate::config::Config;
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Map, Value, json};
use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const BUSY: u64 = 90_000;
const IDLE: u64 = 24 * 3_600_000;
const TASKS: u32 = 24;

pub static SERVICE: Service = Service {
    id: "hermes",
    name: "Hermes",
    about: "Profiles, boards, tokens and cost of Hermes Agent, read from its own folder",
    group: "Assistants",
    help: "Only needed to show task titles or if Hermes keeps its data somewhere else",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "home",
            title: "Hermes folder",
            ask: Ask::Text("Found by itself when empty"),
            needed: false,
        },
        Field {
            key: "titles",
            title: "Show task titles",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &["hermes"],
    check,
};

fn home(account: Option<&Account>) -> PathBuf {
    match account.map_or("", |account| account.text("home")) {
        "" => sessions::hermes_home(),
        folder => PathBuf::from(folder),
    }
}

fn check(account: &Account) -> Result<String, String> {
    let home = home(Some(account));
    if !home.is_dir() {
        return Err("There is no Hermes folder there".to_owned());
    }
    let office = office(&home, false, now_ms(), sessions::running);
    Ok(format!(
        "Found {} profiles and {} boards",
        office["profiles"].as_array().map_or(0, Vec::len),
        office["boards"].as_array().map_or(0, Vec::len),
    ))
}

pub fn register(registry: &mut Registry) {
    registry.service(&SERVICE);
    let config: Arc<Config> = registry.config.clone();
    registry.topic("hermes", move |hub| {
        hub.collect("hermes", Duration::from_secs(10), move || {
            let account = config.account(SERVICE.id);
            let titles = account.as_ref().is_some_and(|account| account.on("titles"));
            Some(office(
                &home(account.as_ref()),
                titles,
                now_ms(),
                sessions::running,
            ))
        })
    });
}

fn office(home: &Path, titles: bool, now: u64, running: fn(u64) -> bool) -> Value {
    let installed = home.join("state.db").is_file() || home.join("profiles").is_dir();
    let gateway = read_json(&home.join("gateway_state.json")).is_some_and(|state| {
        state["gateway_state"] == "running" && state["pid"].as_u64().is_none_or(running)
    });
    json!({
        "installed": installed,
        "gateway": gateway,
        "titles": titles,
        "profiles": profiles(home, gateway, now),
        "boards": boards(home, titles),
    })
}

fn read_json(file: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

fn folders(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut found = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect::<Vec<_>>();
    found.sort();
    found
}

fn query(database: &Path, sql: &str) -> Vec<Vec<Value>> {
    sqlite::rows(database, sql).unwrap_or_else(|error| {
        crate::log::write(&format!("Hermes: {error}"));
        Vec::new()
    })
}

fn profiles(home: &Path, gateway: bool, now: u64) -> Vec<Value> {
    let mut found = folders(&home.join("profiles"))
        .into_iter()
        .filter(|(_, folder)| folder.join("state.db").is_file())
        .map(|(name, folder)| profile(&name, &folder.join("state.db"), "", gateway, now))
        .collect::<Vec<_>>();
    let main = home.join("state.db");
    if main.is_file() {
        let named = query(
            &main,
            "SELECT DISTINCT profile_name FROM sessions WHERE profile_name <> ''",
        );
        for name in named.iter().filter_map(|row| row.first()?.as_str()) {
            if found.iter().all(|known| known["name"] != name) {
                let only = format!(" AND profile_name = '{}'", name.replace('\'', "''"));
                found.push(profile(name, &main, &only, gateway, now));
            }
        }
    }
    found.sort_by_key(|profile| {
        (
            ["busy", "idle", "offline"]
                .iter()
                .position(|state| profile["state"] == *state),
            Reverse(profile["at"].as_u64()),
        )
    });
    found
}

fn profile(name: &str, database: &Path, only: &str, gateway: bool, now: u64) -> Value {
    let totals = query(
        database,
        &format!(
            "SELECT COUNT(*),
                COALESCE(SUM(input_tokens), 0) + COALESCE(SUM(output_tokens), 0),
                COALESCE(SUM(COALESCE(actual_cost_usd, estimated_cost_usd, 0)), 0),
                MAX(COALESCE(last_activity_at, started_at, ended_at))
            FROM sessions WHERE hidden = 0 AND archived = 0{only}"
        ),
    );
    let total = |column: usize| totals.first().and_then(|row| row.get(column));
    let at = total(3)
        .and_then(Value::as_f64)
        .map(|seconds| (seconds * 1_000.) as u64);
    let model = query(
        database,
        &format!(
            "SELECT model FROM sessions WHERE hidden = 0 AND archived = 0 AND model <> ''{only}
            ORDER BY COALESCE(last_activity_at, started_at) DESC LIMIT 1"
        ),
    );
    let state = match at.map(|at| now.saturating_sub(at)) {
        Some(quiet) if gateway && quiet <= BUSY => "busy",
        Some(quiet) if gateway && quiet <= IDLE => "idle",
        _ => "offline",
    };
    json!({
        "name": name,
        "state": state,
        "sessions": total(0),
        "tokens": total(1),
        "cost": total(2),
        "at": at,
        "model": model.first().and_then(|row| row.first()),
    })
}

fn boards(home: &Path, titles: bool) -> Vec<Value> {
    folders(&home.join("kanban").join("boards"))
        .into_iter()
        .filter(|(_, folder)| folder.join("kanban.db").is_file())
        .map(|(slug, folder)| {
            let database = folder.join("kanban.db");
            let name = read_json(&folder.join("board.json"))
                .and_then(|meta| meta["name"].as_str().map(str::to_owned));
            let counts = query(&database, "SELECT status, COUNT(*) FROM tasks GROUP BY status")
                .into_iter()
                .filter_map(|row| Some((row.first()?.as_str()?.to_owned(), row.get(1)?.clone())))
                .collect::<Map<_, _>>();
            let title = if titles { "substr(title, 1, 120)" } else { "NULL" };
            let tasks = query(
                &database,
                &format!(
                    "SELECT CAST(id AS TEXT), COALESCE(status, 'todo'), {title}, assignee FROM tasks
                    ORDER BY CASE status WHEN 'blocked' THEN 0 WHEN 'doing' THEN 1 WHEN 'in_progress' THEN 1
                        WHEN 'running' THEN 1 WHEN 'review' THEN 2 WHEN 'ready' THEN 3 WHEN 'todo' THEN 3 ELSE 4 END,
                        priority DESC, COALESCE(completed_at, started_at, created_at) DESC
                    LIMIT {TASKS}"
                ),
            )
            .into_iter()
            .filter_map(|row| match row.as_slice() {
                [id, status, title, assignee] => Some(
                    json!({"id": id, "status": status, "title": title, "assignee": assignee}),
                ),
                _ => None,
            })
            .collect::<Vec<_>>();
            json!({"name": name.unwrap_or(slug), "counts": counts, "tasks": tasks})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::{CString, c_char, c_int, c_void};

    #[link(name = "winsqlite3")]
    unsafe extern "system" {
        fn sqlite3_open(file: *const c_char, database: *mut *mut c_void) -> c_int;
        fn sqlite3_exec(
            database: *mut c_void,
            sql: *const c_char,
            callback: *const c_void,
            first: *const c_void,
            error: *mut *mut c_char,
        ) -> c_int;
        fn sqlite3_close(database: *mut c_void) -> c_int;
    }

    fn made(file: &Path, sql: &str) {
        let name = CString::new(file.to_str().unwrap()).unwrap();
        let sql = CString::new(sql).unwrap();
        let mut database = std::ptr::null_mut();
        unsafe {
            assert_eq!(sqlite3_open(name.as_ptr(), &mut database), 0);
            let done = sqlite3_exec(
                database,
                sql.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
            );
            assert_eq!(done, 0);
            sqlite3_close(database);
        }
    }

    #[test]
    fn profiles_and_boards_are_counted_and_titles_stay_private() {
        let home = std::env::temp_dir().join(format!("slate-hermes-office-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("profiles/writer")).unwrap();
        fs::create_dir_all(home.join("kanban/boards/shop")).unwrap();
        fs::write(
            home.join("gateway_state.json"),
            r#"{"gateway_state": "running", "pid": 7}"#,
        )
        .unwrap();
        fs::write(
            home.join("kanban/boards/shop/board.json"),
            r#"{"name": "Shop"}"#,
        )
        .unwrap();
        let sessions = "CREATE TABLE sessions (profile_name TEXT, model TEXT, input_tokens INTEGER,
            output_tokens INTEGER, actual_cost_usd REAL, estimated_cost_usd REAL, last_activity_at REAL,
            started_at REAL, ended_at REAL, hidden INTEGER, archived INTEGER);";
        made(
            &home.join("profiles/writer/state.db"),
            &format!(
                "{sessions} INSERT INTO sessions VALUES ('', 'small', 10, 5, NULL, 0.5, 1000, 900, NULL, 0, 0);"
            ),
        );
        made(
            &home.join("state.db"),
            &format!(
                "{sessions} INSERT INTO sessions VALUES ('o''neil', 'big', 1, 1, 2.0, 9.0, 10, 5, NULL, 0, 0);"
            ),
        );
        made(
            &home.join("kanban/boards/shop/kanban.db"),
            "CREATE TABLE tasks (id INTEGER, status TEXT, title TEXT, assignee TEXT, priority INTEGER,
                completed_at REAL, started_at REAL, created_at REAL);
            INSERT INTO tasks VALUES (1, 'done', 'Secret one', NULL, 0, 1, 1, 1), (2, 'blocked', 'Secret two', 'writer', 0, NULL, NULL, 1);",
        );
        let office = office(&home, false, 1_000_000 + 30_000, |pid| pid == 7);
        assert_eq!(office["gateway"], true);
        assert_eq!(office["profiles"][0]["name"], "writer");
        assert_eq!(office["profiles"][0]["state"], "busy");
        assert_eq!(office["profiles"][0]["tokens"], 15);
        assert_eq!(office["profiles"][1]["name"], "o'neil");
        assert_eq!(office["profiles"][1]["cost"], 2.0);
        assert_eq!(office["boards"][0]["counts"]["blocked"], 1);
        assert_eq!(office["boards"][0]["tasks"][0]["status"], "blocked");
        assert!(!office.to_string().contains("Secret"));
        let shown = super::office(&home, true, 1_030_000, |_| false);
        assert_eq!(shown["boards"][0]["tasks"][0]["title"], "Secret two");
        assert_eq!(shown["profiles"][0]["state"], "offline");
        fs::remove_dir_all(home).unwrap();
    }
}
