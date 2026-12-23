use super::rest::{Api, Body, words};
use super::when;
use crate::collect::github::repo_of;
use crate::config::Config;
use crate::services::{Account, Ask, Field, Service};
use crate::wait::{BETWEEN_ASKS, until_every};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(10);
const DETAILED: usize = 12;

pub static SERVICE: Service = Service {
    id: "gitea",
    name: "Gitea or Forgejo",
    about: "Reviews, pull requests and notifications of your own server",
    group: "Work and people",
    help: "In your server's Settings, Applications, make an access token. Give it read and write for issues, repository and notification, and read for user.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "address",
            title: "Server address",
            ask: Ask::Text("https://git.example.com"),
            needed: true,
        },
        Field {
            key: "token",
            title: "Access token",
            ask: Ask::Secret(""),
            needed: true,
        },
    ],
    topics: &["gitea"],
    check: |account| {
        let me = Client::of(account)?.get("user")?;
        Ok(format!(
            "Signed in as {}",
            me["login"].as_str().unwrap_or("you")
        ))
    },
};

struct Client {
    api: Api,
    home: String,
    token: String,
}

fn address(typed: &str) -> Result<String, String> {
    let typed = typed.trim().trim_end_matches('/');
    let full = if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    if (full.starts_with("https://") || full.starts_with("http://"))
        && !full.contains([' ', '?', '#', '@'])
    {
        Ok(full)
    } else {
        Err("The server address does not look right".to_owned())
    }
}

impl Client {
    fn of(account: &Account) -> Result<Self, String> {
        Ok(Self {
            api: Api::new("Gitea"),
            home: address(account.text("address"))?,
            token: account.secret("token").ok_or("Fill in the access token")?,
        })
    }

    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
        let token = format!("token {}", self.token);
        let reply = self.api.send(
            method,
            &format!("{}/api/v1/{path}", self.home),
            &[("Authorization", &token), ("Accept", "application/json")],
            body.map_or(Body::None, Body::Json),
        )?;
        let status = reply.status;
        if status >= 400 {
            return Err(self.api.expect(reply).err().unwrap_or_default());
        }
        Ok((status, reply.body))
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        self.send("GET", path, None).map(|(_, body)| body)
    }

    fn search(&self, what: &str) -> Result<Vec<Value>, String> {
        Ok(self
            .get(&format!("repos/issues/search?state=open&limit=20&{what}"))?
            .as_array()
            .cloned()
            .unwrap_or_default())
    }

    fn pull(
        &self,
        repo: &str,
        number: u64,
        repos: &mut HashMap<String, Value>,
    ) -> Result<Value, String> {
        if !repos.contains_key(repo) {
            repos.insert(repo.to_owned(), self.get(&format!("repos/{repo}"))?);
        }
        let pull = self.get(&format!("repos/{repo}/pulls/{number}"))?;
        let head = pull["head"]["sha"].as_str().unwrap_or_default();
        let status = self.get(&format!("repos/{repo}/commits/{head}/status"))?;
        let reviews = self.get(&format!("repos/{repo}/pulls/{number}/reviews"))?;
        Ok(shape(repo, &pull, &status, &reviews, &repos[repo]))
    }

    fn state(&self) -> Result<Value, String> {
        let login = self.get("user")?["login"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let mut repos = HashMap::new();
        let mut detailed = 0;
        let mut pulls = |what: &str| -> Result<Vec<Value>, String> {
            self.search(&format!("type=pulls&{what}"))?
                .iter()
                .map(|item| {
                    let plain = issue(item);
                    let repo = plain["repo"].as_str().unwrap_or_default().to_owned();
                    let number = plain["number"].as_u64().unwrap_or_default();
                    let at = json!({"repo": repo});
                    if detailed >= DETAILED || repo_of(&at).is_err() {
                        return Ok(plain);
                    }
                    detailed += 1;
                    self.pull(&repo, number, &mut repos)
                })
                .collect()
        };
        let mine = pulls("created=true")?;
        let reviews = pulls("review_requested=true")?;
        let issues = self
            .search("type=issues&assigned=true")?
            .iter()
            .map(issue)
            .collect::<Vec<_>>();
        let notifications = self
            .get("notifications?status-types=unread&limit=30")?
            .as_array()
            .into_iter()
            .flatten()
            .map(|thread| self.notification(thread))
            .collect::<Vec<_>>();
        Ok(json!({
            "state": "ok",
            "login": login,
            "home": self.home,
            "reviews": reviews,
            "mine": mine,
            "issues": issues,
            "notifications": notifications,
            "runs": [],
        }))
    }

    fn notification(&self, thread: &Value) -> Value {
        let subject = &thread["subject"];
        let repo = thread["repository"]["full_name"]
            .as_str()
            .unwrap_or_default();
        let url = subject["html_url"]
            .as_str()
            .filter(|url| !url.is_empty())
            .map_or_else(|| format!("{}/{repo}", self.home), str::to_owned);
        json!({
            "thread": thread["id"].as_u64().map(|id| id.to_string()),
            "repo": repo,
            "title": subject["title"],
            "kind": subject["type"],
            "reason": subject["type"].as_str().unwrap_or("notice").to_lowercase(),
            "at": when::utc(&thread["updated_at"]),
            "url": url,
        })
    }

    fn act(&self, message: &Value) -> Result<String, String> {
        let action = message["act"].as_str().unwrap_or_default();
        if action == "gitea.read" {
            let id = words(message, "thread")?;
            if !id.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err("thread does not look right".to_owned());
            }
            let path = format!("notifications/threads/{id}");
            self.send("PATCH", &format!("{path}?to-status=read"), None)?;
            return until_every(PATIENCE, BETWEEN_ASKS, || {
                self.get(&path).is_ok_and(|now| now["unread"] == false)
            })
            .then(|| "Notification marked read".to_owned())
            .ok_or_else(|| "Gitea still shows it unread".to_owned());
        }
        let repo = repo_of(message)?;
        let number = message["number"].as_u64().ok_or("number is needed")?;
        let head = words(message, "head")?;
        let path = format!("repos/{repo}/pulls/{number}");
        match action {
            "gitea.approve" => {
                let (_, review) = self.send(
                    "POST",
                    &format!("{path}/reviews"),
                    Some(&json!({"event": "APPROVED", "commit_id": head})),
                )?;
                (review["state"] == "APPROVED")
                    .then(|| format!("Approved {repo} #{number}"))
                    .ok_or_else(|| "Gitea did not record the approval".to_owned())
            }
            "gitea.merge" => {
                let live = self.pull(repo, number, &mut HashMap::new())?;
                if live["head"] != head {
                    return Err("It has new commits. Look again before merging".to_owned());
                }
                if live["canMerge"] != true {
                    return Err(
                        "It cannot be merged now. Checks must pass with no conflicts or blocks"
                            .to_owned(),
                    );
                }
                self.send(
                    "POST",
                    &format!("{path}/merge"),
                    Some(&json!({"Do": live["method"], "head_commit_id": head})),
                )?;
                until_every(PATIENCE, BETWEEN_ASKS, || {
                    self.send("GET", &format!("{path}/merge"), None)
                        .is_ok_and(|(status, _)| status == 204)
                })
                .then(|| format!("Merged {repo} #{number}"))
                .ok_or_else(|| "Gitea does not show it merged yet".to_owned())
            }
            other => Err(format!("unknown Gitea action {other}")),
        }
    }
}

fn issue(item: &Value) -> Value {
    json!({
        "repo": item["repository"]["full_name"],
        "number": item["number"],
        "title": item["title"],
        "url": item["html_url"],
        "author": item["user"]["login"],
        "at": when::utc(&item["updated_at"]),
        "draft": item["pull_request"]["draft"] == true,
    })
}

fn shape(repo: &str, pull: &Value, status: &Value, reviews: &Value, home: &Value) -> Value {
    let checks = match status["state"].as_str() {
        Some("success") => "passing",
        Some("failure" | "error") => "failing",
        Some("pending" | "warning") if status["total_count"].as_u64() != Some(0) => "pending",
        _ => "none",
    };
    let mut latest = HashMap::new();
    for review in reviews.as_array().into_iter().flatten() {
        if let state @ ("APPROVED" | "REQUEST_CHANGES") =
            review["state"].as_str().unwrap_or_default()
            && review["dismissed"] != true
        {
            latest.insert(review["user"]["login"].as_str().unwrap_or_default(), state);
        }
    }
    let review = if latest.values().any(|state| *state == "REQUEST_CHANGES") {
        "changes"
    } else if latest.values().any(|state| *state == "APPROVED") {
        "approved"
    } else {
        "none"
    };
    let draft = pull["draft"] == true;
    let mergeable = pull["mergeable"] == true;
    let can = !draft
        && mergeable
        && review != "changes"
        && matches!(checks, "passing" | "none")
        && home["permissions"]["push"] == true;
    json!({
        "repo": repo,
        "number": pull["number"],
        "title": pull["title"],
        "url": pull["html_url"],
        "author": pull["user"]["login"],
        "at": when::utc(&pull["updated_at"]),
        "head": pull["head"]["sha"],
        "draft": draft,
        "checks": checks,
        "review": review,
        "conflicts": !mergeable && !draft,
        "canMerge": can,
        "method": home["default_merge_style"].as_str().unwrap_or("merge"),
    })
}

pub fn state(config: &Arc<Config>) -> Value {
    let Some(account) = config.account("gitea") else {
        return json!({"state": "off"});
    };
    Client::of(&account)
        .and_then(|client| client.state())
        .unwrap_or_else(|error| json!({"state": "error", "error": error}))
}

pub fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let account = config
        .account("gitea")
        .ok_or("Add your Gitea server in Slate on the PC, under Mods")?;
    Client::of(&account)?.act(message).map(Value::from)
}

#[cfg(test)]
mod tests {
    use super::super::rest::fake;
    use super::*;

    fn live(status: &str, mergeable: bool) -> Vec<(u16, &'static str, String)> {
        [
            json!({"permissions": {"push": true}, "default_merge_style": "squash"}),
            json!({"number": 7, "mergeable": mergeable, "head": {"sha": "abc"}}),
            json!({"state": status, "total_count": 1}),
            json!([]),
        ]
        .map(|body| (200, "", body.to_string()))
        .to_vec()
    }

    fn client(replies: Vec<(u16, &str, String)>) -> (Client, fake::Heard) {
        let (home, heard) = fake::server(replies);
        let client = Client {
            api: Api::new("Gitea"),
            home,
            token: "t".to_owned(),
        };
        (client, heard)
    }

    #[test]
    fn merging_looks_at_the_live_pull_request_and_reads_back() {
        let merge = json!({"act": "gitea.merge", "repo": "o/r", "number": 7, "head": "abc"});
        for replies in [live("failure", true), live("success", false)] {
            let (client, heard) = client(replies);
            assert!(client.act(&merge).unwrap_err().contains("cannot be merged"));
            assert_eq!(heard.lock().unwrap().len(), 4);
        }
        let mut replies = live("success", true);
        replies.push((200, "", String::new()));
        replies.push((204, "", String::new()));
        let (client, heard) = client(replies);
        assert_eq!(client.act(&merge).unwrap(), "Merged o/r #7");
        let posted = heard.lock().unwrap()[4].clone();
        assert!(posted.starts_with("POST /api/v1/repos/o/r/pulls/7/merge "));
        assert!(posted.contains("squash") && posted.contains("abc"));
    }

    #[test]
    fn only_a_plain_server_address_is_used() {
        assert_eq!(
            address("git.example.com/").unwrap(),
            "https://git.example.com"
        );
        assert!(address("ftp://x").is_err());
        assert!(address("https://user@host").is_err());
    }
}
