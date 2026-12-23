use super::rest::{Api, Body, now};
use super::when;
use crate::collect::github::{GitHub, repo_of};
use crate::config::Config;
use crate::services::{Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const REPOS: usize = 12;
const KEPT: i64 = 30;
const FRESH: Duration = Duration::from_secs(1_800);

pub static SERVICE: Service = Service {
    id: "stars",
    name: "GitHub stars",
    about: "Stars of repositories you choose",
    group: "Work and people",
    help: "One repository per line, as owner/name. Public repositories need no sign-in. If the GitHub CLI is signed in on this PC, Slate uses it.",
    page: "",
    many: false,
    fields: &[Field {
        key: "repos",
        title: "Repositories",
        ask: Ask::Lines("owner/name"),
        needed: true,
    }],
    topics: &["stars"],
    check: |account| {
        let repos = account.lines("repos");
        if let Some(bad) = repos.iter().find(|repo| named(repo).is_none()) {
            return Err(format!("{bad} is not a repository. Write owner/name"));
        }
        let first = named(repos.first().ok_or("Add a repository")?).unwrap_or_default();
        let count = count(&Api::new("GitHub"), "https://api.github.com", None, &first)?;
        Ok(format!("{first} has {count} stars"))
    },
};

fn named(text: &str) -> Option<String> {
    let text = text.trim();
    let text = ["https://github.com/", "http://github.com/", "github.com/"]
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text)
        .trim_end_matches('/');
    let text = text.strip_suffix(".git").unwrap_or(text);
    repo_of(&json!({"repo": text})).ok().map(str::to_owned)
}

fn count(api: &Api, base: &str, token: Option<&str>, repo: &str) -> Result<u64, String> {
    let bearer = token.map(|token| format!("Bearer {token}"));
    let mut headers = vec![("Accept", "application/vnd.github+json")];
    if let Some(bearer) = &bearer {
        headers.push(("Authorization", bearer));
    }
    let reply = api.send("GET", &format!("{base}/repos/{repo}"), &headers, Body::None)?;
    match reply.status {
        200 => reply.body["stargazers_count"]
            .as_u64()
            .ok_or_else(|| "GitHub gave no count".to_owned()),
        404 => Err(format!("{repo} was not found")),
        403 => Err("GitHub asked to slow down. Sign in with gh auth login on the PC".to_owned()),
        _ => api.expect(reply).map(|_| 0),
    }
}

type History = BTreeMap<String, BTreeMap<String, u64>>;

fn record(history: &mut History, repo: &str, today: i64, stars: u64) -> Value {
    let days = history.entry(repo.to_owned()).or_default();
    days.insert(when::date(today), stars);
    let oldest = when::date(today - KEPT);
    days.retain(|day, _| *day >= oldest);
    let since = |back: i64| {
        let limit = when::date(today - back);
        days.range(..=limit)
            .next_back()
            .map(|(_, then)| stars as i64 - *then as i64)
    };
    json!({
        "repo": repo,
        "stars": stars,
        "day": since(1),
        "week": since(7),
        "line": days.values().collect::<Vec<_>>(),
    })
}

type Counted = (Instant, Result<u64, String>);

pub struct Stars {
    config: Arc<Config>,
    api: Api,
    github: GitHub,
    read: Mutex<HashMap<String, Counted>>,
}

impl Stars {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            api: Api::new("GitHub"),
            github: GitHub::default(),
            read: Mutex::default(),
        }
    }

    pub fn state(&self) -> Value {
        let Some(account) = self.config.account("stars") else {
            return json!({"state": "off"});
        };
        let path = self.config.folder().join("stars.json");
        let mut history: History = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let today = (now() / 86_400) as i64;
        let mut read = self.read.lock().unwrap();
        let repos = account
            .lines("repos")
            .into_iter()
            .filter_map(named)
            .take(REPOS)
            .map(|repo| {
                let found = match read.get(&repo) {
                    Some((at, found)) if at.elapsed() < FRESH => found.clone(),
                    _ => {
                        let token = self.github.token().ok();
                        let found =
                            count(&self.api, "https://api.github.com", token.as_deref(), &repo);
                        read.insert(repo.clone(), (Instant::now(), found.clone()));
                        found
                    }
                };
                match found {
                    Ok(stars) => record(&mut history, &repo, today, stars),
                    Err(error) => json!({"repo": repo, "error": error}),
                }
            })
            .collect::<Vec<_>>();
        if let Err(error) = std::fs::write(&path, json!(history).to_string()) {
            crate::log::write(&format!("stars: {error}"));
        }
        json!({"state": "ok", "repos": repos})
    }
}

#[cfg(test)]
mod tests {
    use super::super::rest::fake;
    use super::*;

    #[test]
    fn the_change_is_measured_against_yesterday_and_a_week_ago() {
        let mut history = History::new();
        let today = when::days(2026, 3, 20);
        assert!(record(&mut history, "o/r", today - 40, 1)["day"].is_null());
        record(&mut history, "o/r", today - 8, 10);
        record(&mut history, "o/r", today - 2, 14);
        let shown = record(&mut history, "o/r", today, 20);
        assert_eq!(shown["day"], 6);
        assert_eq!(shown["week"], 10);
        assert_eq!(shown["line"], json!([10, 14, 20]));
    }

    #[test]
    fn a_repository_is_read_from_an_address_and_nothing_else_reaches_the_path() {
        assert_eq!(named("https://github.com/o/r.git/").unwrap(), "o/r");
        assert!(named("o/r/../x").is_none());
        let (base, heard) =
            fake::server(vec![(200, "", json!({"stargazers_count": 5}).to_string())]);
        assert_eq!(count(&Api::new("GitHub"), &base, None, "o/r").unwrap(), 5);
        assert!(heard.lock().unwrap()[0].starts_with("GET /repos/o/r "));
    }
}
