use crate::hub::Hub;
use crate::wait::{BETWEEN_ASKS, until_every};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ureq::Agent;
use ureq::http::{HeaderMap, Request};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RARELY: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(10);
const WATCHED_REPOS: usize = 6;
const SHOWN_RUNS: usize = 20;
const LISTS: &str = "query {
  viewer { login }
  reviews: search(query: \"is:pr is:open archived:false review-requested:@me sort:updated\", type: ISSUE, first: 20) { nodes { ...pull } }
  mine: search(query: \"is:pr is:open archived:false author:@me sort:updated\", type: ISSUE, first: 20) { nodes { ...pull } }
  issues: search(query: \"is:issue is:open archived:false assignee:@me sort:updated\", type: ISSUE, first: 20) {
    nodes { ... on Issue { number title url updatedAt repository { nameWithOwner } author { login } } }
  }
}";
const ONE: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) { pullRequest(number: $number) { ...pull } }
}";
const PULL: &str = "
fragment pull on PullRequest {
  number title url updatedAt isDraft mergeable mergeStateStatus reviewDecision headRefOid
  author { login }
  repository { nameWithOwner viewerPermission viewerDefaultMergeMethod }
  commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }
}";

#[derive(Default)]
struct Cache {
    at: Option<Instant>,
    state: Value,
    tagged: HashMap<String, (String, Value)>,
}

pub struct GitHub {
    agent: Agent,
    api: String,
    token: Mutex<Option<(Instant, Result<String, String>)>>,
    blocked: Mutex<u64>,
    cache: Mutex<Cache>,
}

pub struct Reply {
    pub status: u16,
    headers: HeaderMap,
    pub body: Value,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }

    fn refusal(&self) -> String {
        let message = self.body["message"].as_str().unwrap_or("no reason given");
        let detail = self.body["errors"]
            .as_array()
            .and_then(|errors| errors.first())
            .and_then(|error| error.as_str().or_else(|| error["message"].as_str()));
        match detail {
            Some(detail) => format!("GitHub refused: {detail}"),
            None => format!("GitHub refused: {message}"),
        }
    }

    pub fn expect(self, status: u16) -> Result<Value, String> {
        if self.status == status {
            Ok(self.body)
        } else {
            Err(self.refusal())
        }
    }
}

impl Default for GitHub {
    fn default() -> Self {
        Self {
            agent: Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(20)))
                .http_status_as_error(false)
                .user_agent("Slate")
                .build()
                .into(),
            api: "https://api.github.com".to_owned(),
            token: Mutex::new(None),
            blocked: Mutex::new(0),
            cache: Mutex::default(),
        }
    }
}

impl GitHub {
    #[cfg(test)]
    pub fn at(api: String) -> Self {
        Self {
            api,
            token: Mutex::new(Some((Instant::now(), Ok("test".to_owned())))),
            ..Self::default()
        }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("github", RARELY, || Some(self.state()))
    }

    fn state(&self) -> Value {
        let mut cache = self.cache.lock().unwrap();
        if cache.at.is_none_or(|at| at.elapsed() >= RARELY) {
            match self.read(&mut cache.tagged) {
                Ok(state) => cache.state = state,
                Err(error) => {
                    cache.state["state"] = "error".into();
                    cache.state["error"] = error.into();
                }
            }
            cache.at = Some(Instant::now());
        }
        cache.state.clone()
    }

    pub fn token(&self) -> Result<String, String> {
        let mut token = self.token.lock().unwrap();
        if let Some((at, found)) = &*token
            && (found.is_ok() || at.elapsed() < RARELY)
        {
            return found.clone();
        }
        let found = match std::process::Command::new("gh")
            .args(["auth", "token", "--hostname", "github.com"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Err(_) => Err("Install the GitHub CLI on the PC and run gh auth login".to_owned()),
            Ok(out) => {
                let found = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                if out.status.success() && !found.is_empty() {
                    Ok(found)
                } else {
                    Err("GitHub is signed out. Run gh auth login on the PC".to_owned())
                }
            }
        };
        token.insert((Instant::now(), found)).1.clone()
    }

    pub fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        tag: Option<&str>,
    ) -> Result<Reply, String> {
        let wait = self.blocked.lock().unwrap().saturating_sub(now());
        if wait > 0 {
            return Err(limited(wait));
        }
        let mut request = Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.api))
            .header("Authorization", format!("Bearer {}", self.token()?))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(tag) = tag {
            request = request.header("If-None-Match", tag);
        }
        let unbuilt = |error: ureq::http::Error| error.to_string();
        let sent = if method == "GET" {
            self.agent.run(request.body(()).map_err(unbuilt)?)
        } else {
            let text = body.map(Value::to_string).unwrap_or_default();
            self.agent.run(request.body(text).map_err(unbuilt)?)
        };
        let mut response = sent.map_err(unanswered)?;
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let text = response.body_mut().read_to_string().map_err(unanswered)?;
        let reply = Reply {
            status,
            headers,
            body: serde_json::from_str(&text).unwrap_or_default(),
        };
        if status == 401 {
            *self.token.lock().unwrap() = None;
            return Err("GitHub is signed out. Run gh auth login on the PC".to_owned());
        }
        if status == 403 || status == 429 {
            let number = |name| {
                reply
                    .header(name)
                    .and_then(|value| value.parse::<u64>().ok())
            };
            let until = number("retry-after")
                .map(|seconds| now() + seconds)
                .or_else(|| {
                    (number("x-ratelimit-remaining") == Some(0))
                        .then(|| number("x-ratelimit-reset"))
                        .flatten()
                });
            if let Some(until) = until {
                *self.blocked.lock().unwrap() = until;
                return Err(limited(until.saturating_sub(now())));
            }
        }
        Ok(reply)
    }

    fn get(
        &self,
        tagged: &mut HashMap<String, (String, Value)>,
        path: &str,
    ) -> Result<Option<Value>, String> {
        let tag = tagged.get(path).map(|(tag, _)| tag.as_str());
        let reply = self.send("GET", path, None, tag)?;
        match reply.status {
            304 => Ok(tagged.get(path).map(|(_, body)| body.clone())),
            200 => {
                if let Some(tag) = reply.header("etag") {
                    tagged.insert(path.to_owned(), (tag.to_owned(), reply.body.clone()));
                }
                Ok(Some(reply.body))
            }
            403 | 404 => Ok(None),
            _ => Err(reply.refusal()),
        }
    }

    fn graphql(&self, query: &str, variables: Value) -> Result<Value, String> {
        let mut reply = self
            .send(
                "POST",
                "/graphql",
                Some(&json!({"query": format!("{query}{PULL}"), "variables": variables})),
                None,
            )?
            .expect(200)?;
        if !reply["data"]["viewer"].is_null() || !reply["data"]["repository"].is_null() {
            return Ok(reply["data"].take());
        }
        Err(reply
            .pointer("/errors/0/message")
            .and_then(Value::as_str)
            .map_or_else(
                || "GitHub sent nothing back".to_owned(),
                |message| format!("GitHub refused: {message}"),
            ))
    }

    fn read(&self, tagged: &mut HashMap<String, (String, Value)>) -> Result<Value, String> {
        let found = self.graphql(LISTS, json!({}))?;
        let listed = |key: &str, reduce: fn(&Value) -> Value| {
            found[key]["nodes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|node| node["number"].is_u64())
                .map(reduce)
                .collect::<Vec<_>>()
        };
        let reviews = listed("reviews", pull);
        let mine = listed("mine", pull);
        let issues = listed("issues", issue);
        let notifications = self
            .get(tagged, "/notifications?per_page=30")?
            .and_then(|list| {
                list.as_array()
                    .map(|list| list.iter().map(notification).collect::<Vec<_>>())
            })
            .unwrap_or_default();
        let mut runs = Vec::new();
        for repo in involved([&reviews, &mine, &issues]) {
            let path = format!("/repos/{repo}/actions/runs?per_page=5");
            if let Some(found) = self.get(tagged, &path)? {
                runs.extend(
                    found["workflow_runs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|found| workflow_run(&repo, found)),
                );
            }
        }
        runs.sort_by(|a, b| b["at"].as_str().cmp(&a["at"].as_str()));
        runs.truncate(SHOWN_RUNS);
        Ok(json!({
            "state": "ok",
            "login": found["viewer"]["login"],
            "reviews": reviews,
            "mine": mine,
            "issues": issues,
            "notifications": notifications,
            "runs": runs,
        }))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let said = match message["act"].as_str().unwrap_or_default() {
            "github.read" => self.mark_read(message),
            "github.rerun" => self.rerun(message),
            "github.approve" => self.approve(message),
            "github.merge" => self.merge(message),
            other => Err(format!("unknown GitHub action {other}")),
        };
        self.cache.lock().unwrap().at = None;
        said.map(Value::from)
    }

    fn mark_read(&self, message: &Value) -> Result<String, String> {
        let id = message["thread"]
            .as_str()
            .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
            .ok_or("github.read needs thread")?;
        let path = format!("/notifications/threads/{id}");
        self.send("PATCH", &path, None, None)?.expect(205)?;
        until_every(PATIENCE, BETWEEN_ASKS, || {
            self.send("GET", &path, None, None)
                .is_ok_and(|reply| reply.body["unread"] == false)
        })
        .then(|| "Notification marked read".to_owned())
        .ok_or_else(|| "GitHub still shows it unread".to_owned())
    }

    fn rerun(&self, message: &Value) -> Result<String, String> {
        let repo = repo_of(message)?;
        let id = message["run"].as_u64().ok_or("github.rerun needs run")?;
        let path = format!("/repos/{repo}/actions/runs/{id}");
        let before = self.send("GET", &path, None, None)?.expect(200)?;
        self.send("POST", &format!("{path}/rerun-failed-jobs"), None, None)?
            .expect(201)?;
        until_every(PATIENCE, BETWEEN_ASKS, || {
            self.send("GET", &path, None, None).is_ok_and(|reply| {
                reply.body["run_attempt"].as_u64() > before["run_attempt"].as_u64()
                    || reply.body["status"]
                        .as_str()
                        .is_some_and(|status| status != "completed")
            })
        })
        .then(|| {
            format!(
                "Failed jobs of {} are running again",
                before["name"].as_str().unwrap_or("the run")
            )
        })
        .ok_or_else(|| "GitHub accepted it, but the run has not restarted yet".to_owned())
    }

    fn approve(&self, message: &Value) -> Result<String, String> {
        let repo = repo_of(message)?;
        let number = message["number"]
            .as_u64()
            .ok_or("github.approve needs number")?;
        let head = message["head"]
            .as_str()
            .ok_or("github.approve needs head")?;
        let path = format!("/repos/{repo}/pulls/{number}/reviews");
        let review = self
            .send(
                "POST",
                &path,
                Some(&json!({"event": "APPROVE", "commit_id": head})),
                None,
            )?
            .expect(200)?;
        let id = review["id"].as_u64().ok_or("GitHub made no review")?;
        let stored = self
            .send("GET", &format!("{path}/{id}"), None, None)?
            .expect(200)?;
        (stored["state"] == "APPROVED")
            .then(|| format!("Approved {repo} #{number}"))
            .ok_or_else(|| "GitHub did not record the approval".to_owned())
    }

    fn merge(&self, message: &Value) -> Result<String, String> {
        let repo = repo_of(message)?;
        let number = message["number"]
            .as_u64()
            .ok_or("github.merge needs number")?;
        let head = message["head"].as_str().ok_or("github.merge needs head")?;
        let (owner, name) = repo.split_once('/').ok_or("github.merge needs repo")?;
        let found = self.graphql(ONE, json!({"owner": owner, "name": name, "number": number}))?;
        let live = &found["repository"]["pullRequest"];
        if live["headRefOid"] != head {
            return Err("It has new commits. Look again before merging".to_owned());
        }
        let live = pull(live);
        if live["canMerge"] != true {
            return Err(
                "It cannot be merged now. Checks must pass with no conflicts or blocks".to_owned(),
            );
        }
        let path = format!("/repos/{repo}/pulls/{number}/merge");
        self.send(
            "PUT",
            &path,
            Some(&json!({"sha": head, "merge_method": live["method"]})),
            None,
        )?
        .expect(200)?;
        until_every(PATIENCE, BETWEEN_ASKS, || {
            self.send("GET", &path, None, None)
                .is_ok_and(|reply| reply.status == 204)
        })
        .then(|| format!("Merged {repo} #{number}"))
        .ok_or_else(|| "GitHub does not show it merged yet".to_owned())
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn limited(seconds: u64) -> String {
    format!(
        "GitHub asked to slow down. Try again in {} min",
        seconds.div_ceil(60).max(1)
    )
}

fn unanswered(error: ureq::Error) -> String {
    format!("GitHub did not answer: {error}")
}

pub fn repo_of(message: &Value) -> Result<&str, String> {
    let part = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    };
    message["repo"]
        .as_str()
        .filter(|repo| {
            repo.split_once('/')
                .is_some_and(|(owner, name)| part(owner) && part(name))
        })
        .ok_or_else(|| "a repository is needed".to_owned())
}

fn pull(node: &Value) -> Value {
    let checks = match node
        .pointer("/commits/nodes/0/commit/statusCheckRollup/state")
        .and_then(Value::as_str)
    {
        Some("SUCCESS") => "passing",
        Some("FAILURE" | "ERROR") => "failing",
        Some(_) => "pending",
        None => "none",
    };
    let writes = matches!(
        node["repository"]["viewerPermission"].as_str(),
        Some("ADMIN" | "MAINTAIN" | "WRITE")
    );
    let clean = matches!(
        node["mergeStateStatus"].as_str(),
        Some("CLEAN" | "HAS_HOOKS")
    );
    json!({
        "repo": node["repository"]["nameWithOwner"],
        "number": node["number"],
        "title": node["title"],
        "url": node["url"],
        "author": node["author"]["login"],
        "at": node["updatedAt"],
        "head": node["headRefOid"],
        "draft": node["isDraft"],
        "checks": checks,
        "review": match node["reviewDecision"].as_str() {
            Some("APPROVED") => "approved",
            Some("CHANGES_REQUESTED") => "changes",
            Some("REVIEW_REQUIRED") => "required",
            _ => "none",
        },
        "conflicts": node["mergeable"] == "CONFLICTING",
        "canMerge": writes
            && clean
            && node["mergeable"] == "MERGEABLE"
            && node["isDraft"] == false
            && matches!(checks, "passing" | "none"),
        "method": node["repository"]["viewerDefaultMergeMethod"]
            .as_str()
            .map(str::to_ascii_lowercase),
    })
}

fn issue(node: &Value) -> Value {
    json!({
        "repo": node["repository"]["nameWithOwner"],
        "number": node["number"],
        "title": node["title"],
        "url": node["url"],
        "author": node["author"]["login"],
        "at": node["updatedAt"],
    })
}

fn notification(thread: &Value) -> Value {
    let repo = thread["repository"]["full_name"]
        .as_str()
        .unwrap_or_default();
    let kind = thread["subject"]["type"].as_str().unwrap_or_default();
    json!({
        "thread": thread["id"],
        "repo": repo,
        "title": thread["subject"]["title"],
        "kind": kind,
        "reason": thread["reason"].as_str().map(|reason| reason.replace('_', " ")),
        "at": thread["updated_at"],
        "url": page(repo, kind, thread["subject"]["url"].as_str()),
    })
}

fn page(repo: &str, kind: &str, api: Option<&str>) -> String {
    let home = format!("https://github.com/{repo}");
    let last = api.and_then(|api| api.rsplit('/').next());
    match (kind, last) {
        ("PullRequest", Some(number)) => format!("{home}/pull/{number}"),
        ("Issue", Some(number)) => format!("{home}/issues/{number}"),
        ("Commit", Some(commit)) => format!("{home}/commit/{commit}"),
        ("Discussion", _) => format!("{home}/discussions"),
        ("CheckSuite" | "WorkflowRun", _) => format!("{home}/actions"),
        ("Release", _) => format!("{home}/releases"),
        _ => home,
    }
}

fn involved(lists: [&Vec<Value>; 3]) -> Vec<String> {
    let mut items = lists.into_iter().flatten().collect::<Vec<_>>();
    items.sort_by(|a, b| b["at"].as_str().cmp(&a["at"].as_str()));
    let mut repos = Vec::<String>::new();
    for repo in items.iter().filter_map(|item| item["repo"].as_str()) {
        if repos.len() < WATCHED_REPOS && !repos.iter().any(|known| known == repo) {
            repos.push(repo.to_owned());
        }
    }
    repos
}

pub fn workflow_run(repo: &str, run: &Value) -> Value {
    let status = match (run["status"].as_str(), run["conclusion"].as_str()) {
        (Some("completed"), Some("success")) => "passing",
        (Some("completed"), Some("failure" | "timed_out" | "startup_failure")) => "failing",
        (Some("completed"), Some("cancelled")) => "cancelled",
        (Some("completed"), Some("action_required")) => "waiting",
        (Some("completed"), _) => "skipped",
        (Some("in_progress"), _) => "running",
        _ => "queued",
    };
    json!({
        "repo": repo,
        "run": run["id"],
        "name": run["name"],
        "title": run["display_title"],
        "branch": run["head_branch"],
        "status": status,
        "at": run["created_at"],
        "url": run["html_url"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    fn fake(replies: Vec<(u16, &str, String)>) -> (GitHub, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::<Mutex<Vec<String>>>::default();
        let seen = asked.clone();
        let replies = replies
            .into_iter()
            .map(|(status, headers, body)| {
                format!(
                    "HTTP/1.1 {status} X\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            })
            .collect::<Vec<_>>();
        std::thread::spawn(move || {
            for reply in replies {
                let (mut socket, _) = listener.accept().unwrap();
                let mut got = Vec::new();
                let mut piece = [0; 4096];
                loop {
                    let length = socket.read(&mut piece).unwrap();
                    got.extend_from_slice(&piece[..length]);
                    let text = String::from_utf8_lossy(&got).into_owned();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let wanted = head
                        .to_ascii_lowercase()
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length: ")?.parse().ok())
                        .unwrap_or(0usize);
                    if body.len() >= wanted || length == 0 {
                        seen.lock().unwrap().push(text);
                        break;
                    }
                }
                socket.write_all(reply.as_bytes()).unwrap();
            }
        });
        let github = GitHub {
            api,
            token: Mutex::new(Some((Instant::now(), Ok("test".to_owned())))),
            ..GitHub::default()
        };
        (github, asked)
    }

    fn node(state: &str, merge: &str) -> Value {
        json!({
            "number": 7,
            "title": "A change",
            "url": "https://github.com/o/r/pull/7",
            "updatedAt": "2026-01-02T00:00:00Z",
            "isDraft": false,
            "mergeable": "MERGEABLE",
            "mergeStateStatus": merge,
            "reviewDecision": "APPROVED",
            "headRefOid": "abc",
            "author": {"login": "someone"},
            "repository": {"nameWithOwner": "o/r", "viewerPermission": "WRITE", "viewerDefaultMergeMethod": "SQUASH"},
            "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": state}}}]},
        })
    }

    #[test]
    fn a_refused_sign_in_is_not_asked_for_again_at_once() {
        let github = GitHub::default();
        *github.token.lock().unwrap() = Some((Instant::now(), Err("Signed out".to_owned())));
        assert_eq!(github.token(), Err("Signed out".to_owned()));
    }

    #[test]
    fn a_pull_request_can_be_merged_only_when_checks_pass_and_nothing_blocks_it() {
        let ready = pull(&node("SUCCESS", "CLEAN"));
        assert_eq!(ready["canMerge"], true);
        assert_eq!(ready["method"], "squash");
        assert_eq!(ready["checks"], "passing");
        assert_eq!(ready["review"], "approved");
        assert_eq!(pull(&node("FAILURE", "CLEAN"))["canMerge"], false);
        assert_eq!(pull(&node("PENDING", "CLEAN"))["canMerge"], false);
        assert_eq!(pull(&node("SUCCESS", "BLOCKED"))["canMerge"], false);
        let mut reader = node("SUCCESS", "CLEAN");
        reader["repository"]["viewerPermission"] = "READ".into();
        assert_eq!(pull(&reader)["canMerge"], false);
    }

    #[test]
    fn notifications_and_runs_are_reduced_to_what_the_tablet_shows() {
        let thread = json!({
            "id": "12",
            "reason": "review_requested",
            "repository": {"full_name": "o/r"},
            "subject": {"type": "PullRequest", "title": "A change", "url": "https://api.github.com/repos/o/r/pulls/7"},
        });
        let shown = notification(&thread);
        assert_eq!(shown["url"], "https://github.com/o/r/pull/7");
        assert_eq!(shown["reason"], "review requested");
        assert_eq!(
            page("o/r", "CheckSuite", None),
            "https://github.com/o/r/actions"
        );
        let failed = json!({"id": 3, "status": "completed", "conclusion": "failure"});
        assert_eq!(workflow_run("o/r", &failed)["status"], "failing");
        assert_eq!(
            workflow_run("o/r", &json!({"status": "in_progress"}))["status"],
            "running"
        );
        let item = |repo: &str, at: &str| json!({"repo": repo, "at": at});
        assert_eq!(
            involved([
                &vec![item("o/old", "1"), item("o/new", "3")],
                &vec![item("o/new", "2")],
                &vec![]
            ]),
            ["o/new", "o/old"]
        );
    }

    #[test]
    fn only_real_repository_names_reach_a_path() {
        assert!(repo_of(&json!({"repo": "some-owner/a.repo_1"})).is_ok());
        for bad in ["", "o", "o/..", "../x", "o/r/pulls", "o/r?x=1", "o /r"] {
            assert!(repo_of(&json!({"repo": bad})).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_unchanged_answer_is_served_from_the_tag_and_a_limit_stops_all_asking() {
        let (github, asked) = fake(vec![
            (200, "ETag: \"a\"\r\n", "[1]".to_owned()),
            (304, "", String::new()),
            (429, "Retry-After: 120\r\n", "{}".to_owned()),
        ]);
        let mut tagged = HashMap::new();
        assert_eq!(github.get(&mut tagged, "/x").unwrap(), Some(json!([1])));
        assert_eq!(github.get(&mut tagged, "/x").unwrap(), Some(json!([1])));
        assert!(github.get(&mut tagged, "/x").unwrap_err().contains("2 min"));
        assert!(
            github
                .get(&mut tagged, "/x")
                .unwrap_err()
                .contains("slow down")
        );
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 3);
        assert!(
            asked[1]
                .to_ascii_lowercase()
                .contains("if-none-match: \"a\"")
        );
    }

    #[test]
    fn marking_read_is_confirmed_by_reading_back() {
        let (github, asked) = fake(vec![
            (205, "", String::new()),
            (200, "", json!({"unread": false}).to_string()),
        ]);
        let said = github.act(&json!({"act": "github.read", "thread": "12"}));
        assert_eq!(said.unwrap(), "Notification marked read");
        assert!(asked.lock().unwrap()[0].starts_with("PATCH /notifications/threads/12 "));
    }

    #[test]
    fn merging_checks_the_live_pull_request_first() {
        let live = |state: &str| {
            json!({"data": {"repository": {"pullRequest": node(state, "CLEAN")}}}).to_string()
        };
        let act = json!({"act": "github.merge", "repo": "o/r", "number": 7, "head": "abc"});
        let (github, asked) = fake(vec![(200, "", live("FAILURE"))]);
        assert!(github.act(&act).unwrap_err().contains("cannot be merged"));
        assert_eq!(asked.lock().unwrap().len(), 1);
        let (github, asked) = fake(vec![
            (200, "", live("SUCCESS")),
            (200, "", json!({"merged": true}).to_string()),
            (204, "", String::new()),
        ]);
        assert_eq!(github.act(&act).unwrap(), "Merged o/r #7");
        let put = asked.lock().unwrap()[1].clone();
        assert!(put.starts_with("PUT /repos/o/r/pulls/7/merge "));
        assert!(put.contains("squash") && put.contains("abc"));
    }

    #[test]
    #[ignore = "reads the signed-in GitHub account"]
    fn show_the_github_counts() {
        let github = GitHub::default();
        let mut tagged = HashMap::new();
        for _ in 0..2 {
            let started = Instant::now();
            let state = github.read(&mut tagged).unwrap();
            for key in ["reviews", "mine", "issues", "notifications", "runs"] {
                println!("{key}: {}", state[key].as_array().unwrap().len());
            }
            println!("{:?}, {} tagged", started.elapsed(), tagged.len());
        }
    }
}
