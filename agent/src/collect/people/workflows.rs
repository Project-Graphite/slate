use super::when;
use crate::collect::github::{GitHub, repo_of, workflow_run};
use crate::config::Config;
use crate::hub::Hub;
use crate::services::{Account, Ask, Field, Service};
use crate::wait::{BETWEEN_ASKS, until_every};
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(12);
const RARELY: Duration = Duration::from_secs(60);
const BUSY: Duration = Duration::from_secs(10);

pub static SERVICE: Service = Service {
    id: "workflows",
    name: "GitHub workflows",
    about: "Start a workflow and follow it",
    group: "Work and people",
    help: "The workflow must have workflow_dispatch in its on: section. Slate uses the GitHub CLI's sign-in on this PC (gh auth login). Give inputs one per line as name=value. You can change them on the device before starting.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "Name",
            ask: Ask::Text("Deploy the site"),
            needed: true,
        },
        Field {
            key: "repo",
            title: "Repository",
            ask: Ask::Text("owner/name"),
            needed: true,
        },
        Field {
            key: "workflow",
            title: "Workflow file",
            ask: Ask::Text("deploy.yml"),
            needed: true,
        },
        Field {
            key: "branch",
            title: "Branch",
            ask: Ask::Text("The default branch"),
            needed: false,
        },
        Field {
            key: "inputs",
            title: "Inputs",
            ask: Ask::Lines("environment=staging"),
            needed: false,
        },
    ],
    topics: &["workflows"],
    check: |account| {
        let github = GitHub::default();
        let found = github
            .send("GET", &path(account)?, None, None)?
            .expect(200)?;
        Ok(format!(
            "Found {}",
            found["name"].as_str().unwrap_or("the workflow")
        ))
    },
};

fn path(account: &Account) -> Result<String, String> {
    let repo = repo_of(&json!({"repo": account.text("repo")}))?.to_owned();
    let workflow = account.text("workflow");
    if workflow.is_empty()
        || workflow.starts_with('.')
        || !workflow
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    {
        return Err("The workflow is a file name such as deploy.yml".to_owned());
    }
    Ok(format!("/repos/{repo}/actions/workflows/{workflow}"))
}

fn inputs(account: &Account) -> Vec<(&str, &str)> {
    account
        .lines("inputs")
        .into_iter()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .filter(|(key, _)| !key.is_empty())
        .collect()
}

fn latest(github: &GitHub, account: &Account) -> Result<Option<Value>, String> {
    let path = format!("{}/runs?per_page=1&event=workflow_dispatch", path(account)?);
    let found = github.send("GET", &path, None, None)?.expect(200)?;
    Ok(found["workflow_runs"].get(0).cloned())
}

pub struct Workflows {
    config: Arc<Config>,
    github: GitHub,
}

impl Workflows {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            github: GitHub::default(),
        }
    }

    fn state(&self) -> (Value, bool) {
        let mut busy = false;
        let list = self
            .config
            .accounts("workflows")
            .iter()
            .map(|account| {
                let mut shown = json!({
                    "id": account.id,
                    "name": account.text("name"),
                    "repo": account.text("repo"),
                    "inputs": inputs(account)
                        .iter()
                        .map(|(key, value)| json!({"key": key, "value": value}))
                        .collect::<Vec<_>>(),
                });
                match latest(&self.github, account) {
                    Ok(Some(run)) => {
                        let mut reduced = workflow_run(account.text("repo"), &run);
                        reduced["at"] = run["run_started_at"]
                            .as_str()
                            .or_else(|| run["created_at"].as_str())
                            .and_then(when::epoch)
                            .map(when::iso)
                            .into();
                        busy |= matches!(reduced["status"].as_str(), Some("running" | "queued"));
                        shown["run"] = reduced;
                    }
                    Ok(None) => {}
                    Err(error) => shown["error"] = error.into(),
                }
                shown
            })
            .collect::<Vec<_>>();
        (json!({"list": list}), busy)
    }

    pub fn run(&self, hub: &Hub) -> ! {
        loop {
            let interval = hub.wait_watched("workflows");
            let (state, busy) = self.state();
            hub.publish("workflows", &state);
            hub.rest("workflows", if busy { BUSY } else { interval.max(RARELY) });
        }
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        if message["act"] == "workflow.list" {
            return Ok(self
                .config
                .accounts("workflows")
                .iter()
                .map(|account| json!({"id": account.id, "name": account.text("name")}))
                .collect::<Vec<_>>()
                .into());
        }
        let id = super::rest::words(message, "id")?;
        let account = self
            .config
            .accounts("workflows")
            .into_iter()
            .find(|account| account.id == id)
            .ok_or("That workflow is no longer set up in Slate on the PC")?;
        match message["act"].as_str().unwrap_or_default() {
            "workflow.run" => start(&self.github, &account, &message["inputs"]),
            "workflow.cancel" => cancel(&self.github, &account),
            other => Err(format!("unknown workflow action {other}")),
        }
        .map(Value::from)
    }
}

fn start(github: &GitHub, account: &Account, given: &Value) -> Result<String, String> {
    let name = account.text("name");
    let mut chosen = inputs(account)
        .into_iter()
        .map(|(key, value)| (key.to_owned(), Value::from(value)))
        .collect::<Map<_, _>>();
    for (key, value) in given.as_object().into_iter().flatten() {
        if !chosen.contains_key(key) {
            return Err(format!("{key} is not an input of {name}"));
        }
        chosen.insert(key.clone(), value.clone());
    }
    let branch = match account.text("branch") {
        "" => {
            let repo = repo_of(&json!({"repo": account.text("repo")}))?.to_owned();
            let found = github
                .send("GET", &format!("/repos/{repo}"), None, None)?
                .expect(200)?;
            found["default_branch"]
                .as_str()
                .ok_or("GitHub told no default branch")?
                .to_owned()
        }
        branch => branch.to_owned(),
    };
    let before = latest(github, account)?.map(|run| run["id"].clone());
    let reply = github.send(
        "POST",
        &format!("{}/dispatches", path(account)?),
        Some(&json!({"ref": branch, "inputs": chosen})),
        None,
    )?;
    if reply.status != 200 {
        reply.expect(204)?;
    }
    until_every(PATIENCE, BETWEEN_ASKS, || {
        latest(github, account).is_ok_and(|run| run.map(|run| run["id"].clone()) != before)
    })
    .then(|| format!("{name} started on {branch}"))
    .ok_or_else(|| format!("GitHub accepted {name}, but no run shows yet"))
}

fn cancel(github: &GitHub, account: &Account) -> Result<String, String> {
    let name = account.text("name");
    let run = latest(github, account)?
        .filter(|run| run["status"] != "completed")
        .ok_or_else(|| format!("{name} is not running"))?;
    let repo = repo_of(&json!({"repo": account.text("repo")}))?.to_owned();
    let path = format!("/repos/{repo}/actions/runs/{}", run["id"]);
    github
        .send("POST", &format!("{path}/cancel"), None, None)?
        .expect(202)?;
    until_every(PATIENCE, BETWEEN_ASKS, || {
        github
            .send("GET", &path, None, None)
            .is_ok_and(|reply| reply.body["status"] == "completed")
    })
    .then(|| format!("{name} is cancelled"))
    .ok_or_else(|| format!("GitHub is still stopping {name}"))
}

#[cfg(test)]
mod tests {
    use super::super::rest::fake;
    use super::*;
    use crate::services::Entry;

    fn account(folder: &str) -> Account {
        let folder = std::env::temp_dir().join(format!("slate-{folder}-{}", std::process::id()));
        let config = Config::at(folder).unwrap();
        config
            .update(|settings| {
                settings.services.insert(
                    "workflows".to_owned(),
                    vec![Entry {
                        id: "a".to_owned(),
                        values: [
                            ("name", "Deploy"),
                            ("repo", "o/r"),
                            ("workflow", "deploy.yml"),
                            ("branch", "main"),
                            ("inputs", "target=test"),
                        ]
                        .map(|(key, value)| (key.to_owned(), value.to_owned()))
                        .into(),
                    }],
                );
            })
            .unwrap();
        std::fs::remove_dir_all(config.folder()).unwrap();
        config.account("workflows").unwrap()
    }

    #[test]
    fn a_start_is_confirmed_by_a_new_run_and_unknown_inputs_are_refused() {
        let run = |id: u64| json!({"workflow_runs": [{"id": id}]}).to_string();
        let (base, heard) = fake::server(vec![
            (200, "", run(1)),
            (204, "", String::new()),
            (200, "", run(2)),
        ]);
        let github = GitHub::at(base);
        let account = account("workflow");
        assert!(
            start(&github, &account, &json!({"other": "1"}))
                .unwrap_err()
                .contains("not an input")
        );
        assert_eq!(
            start(&github, &account, &json!({"target": "live"})).unwrap(),
            "Deploy started on main"
        );
        let posted = heard.lock().unwrap()[1].clone();
        assert!(posted.starts_with("POST /repos/o/r/actions/workflows/deploy.yml/dispatches "));
        assert!(posted.contains("\"target\":\"live\""));
    }
}
