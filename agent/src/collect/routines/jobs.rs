use super::process::Running;
use crate::apps;
use crate::config::Config;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use crate::wait::until;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NEW_CONSOLE;

const SHOWN: usize = 30;
const EDITORS: [(&str, &str); 8] = [
    ("code", "VS Code"),
    ("cursor", "Cursor"),
    ("windsurf", "Windsurf"),
    ("zed", "Zed"),
    ("subl", "Sublime Text"),
    ("idea", "IntelliJ IDEA"),
    ("rider", "Rider"),
    ("notepad++", "Notepad++"),
];
const TERMINALS: [(&str, &str); 4] = [
    ("wt", "Windows Terminal"),
    ("pwsh", "PowerShell"),
    ("powershell", "Windows PowerShell"),
    ("cmd", "Command Prompt"),
];

pub static JOB: Service = Service {
    id: "job",
    name: "Job or server",
    about: "A build, test or script to run, or a development server to start and stop",
    group: "Routines",
    help: "The command runs in its folder as if typed in a terminal. Give a server its port to see whether it answers.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "Name",
            ask: Ask::Text("Tests"),
            needed: true,
        },
        Field {
            key: "kind",
            title: "Kind",
            ask: Ask::Pick(|| {
                vec![
                    ("task".to_owned(), "Build, test or script".to_owned()),
                    ("server".to_owned(), "Server".to_owned()),
                ]
            }),
            needed: true,
        },
        Field {
            key: "command",
            title: "Command",
            ask: Ask::Text("npm test"),
            needed: true,
        },
        Field {
            key: "folder",
            title: "Folder",
            ask: Ask::Text("The folder it runs in"),
            needed: true,
        },
        Field {
            key: "port",
            title: "Port",
            ask: Ask::Text("3000"),
            needed: false,
        },
        Field {
            key: "address",
            title: "Address to open",
            ask: Ask::Text("http://localhost:3000"),
            needed: false,
        },
    ],
    topics: &["jobs"],
    check: |account| {
        folder(account)?;
        match account.text("port") {
            "" => Ok(format!("{} is ready to start", account.text("name"))),
            port => port
                .parse::<u16>()
                .map(|port| format!("Watching port {port}"))
                .map_err(|_| "The port is a number up to 65535".to_owned()),
        }
    },
};

pub static PROJECT: Service = Service {
    id: "project",
    name: "Project",
    about: "A folder opened in your editor and a terminal with one key",
    group: "Routines",
    help: "The lists show the editors and terminals found on this PC.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "Name",
            ask: Ask::Text("Website"),
            needed: true,
        },
        Field {
            key: "folder",
            title: "Folder",
            ask: Ask::Text("The project's folder"),
            needed: true,
        },
        Field {
            key: "editor",
            title: "Editor",
            ask: Ask::Pick(|| installed(&EDITORS)),
            needed: false,
        },
        Field {
            key: "terminal",
            title: "Terminal",
            ask: Ask::Pick(|| installed(&TERMINALS)),
            needed: false,
        },
    ],
    topics: &["jobs"],
    check: |account| {
        folder(account)?;
        Ok(format!("{} is ready to open", account.text("name")))
    },
};

struct Job {
    running: Option<Running>,
    since: u64,
    took: Option<u64>,
    state: &'static str,
    lines: Vec<String>,
}

#[derive(Default)]
pub struct Jobs(Mutex<HashMap<String, Job>>);

pub static JOBS: LazyLock<Jobs> = LazyLock::new(Jobs::default);

fn folder(account: &Account) -> Result<(), String> {
    Path::new(account.text("folder"))
        .is_dir()
        .then_some(())
        .ok_or_else(|| "That folder does not exist".to_owned())
}

fn found(program: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|folder| ["exe", "cmd"].map(|kind| folder.join(format!("{program}.{kind}"))))
        .find(|path| path.symlink_metadata().is_ok())
}

fn installed(known: &[(&str, &str)]) -> Vec<(String, String)> {
    known
        .iter()
        .filter(|(program, _)| found(program).is_some())
        .map(|(program, name)| ((*program).to_owned(), (*name).to_owned()))
        .collect()
}

fn answers(port: u16) -> bool {
    [
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        SocketAddr::from((Ipv6Addr::LOCALHOST, port)),
    ]
    .iter()
    .any(|address| TcpStream::connect_timeout(address, Duration::from_millis(200)).is_ok())
}

impl Jobs {
    pub fn start(&self, account: &Account) -> Result<String, String> {
        let name = account.text("name");
        folder(account)?;
        let id = account.id.clone();
        let mut jobs = self.0.lock().unwrap();
        if jobs.get(&id).is_some_and(|job| job.running.is_some()) {
            return Err(format!("{name} is already running"));
        }
        if let Ok(port) = account.text("port").parse()
            && answers(port)
        {
            return Err(format!("Something already answers on port {port}"));
        }
        let mut shell = Command::new("cmd.exe");
        shell.raw_arg(format!("/d /s /c \"{}\"", account.text("command")));
        let running = Running::start(shell, account.text("folder"))
            .map_err(|why| format!("{name} did not start: {why}"))?;
        jobs.insert(
            id.clone(),
            Job {
                running: Some(running),
                since: now_ms(),
                took: None,
                state: "running",
                lines: Vec::new(),
            },
        );
        drop(jobs);
        thread::spawn(move || {
            while JOBS.settle(&id) {
                thread::sleep(Duration::from_millis(200));
            }
        });
        Ok(format!("{name} is running"))
    }

    fn settle(&self, id: &str) -> bool {
        let mut jobs = self.0.lock().unwrap();
        let Some(job) = jobs.get_mut(id) else {
            return false;
        };
        let Some(running) = &mut job.running else {
            return false;
        };
        job.lines = running.lines(SHOWN);
        let Some(status) = running
            .ended()
            .or_else(|| running.exited().filter(|status| !status.success()))
        else {
            return true;
        };
        job.state = if status.success() { "done" } else { "failed" };
        job.took = Some(now_ms() - job.since);
        job.running = None;
        false
    }

    pub fn stop(&self, account: &Account) -> Result<String, String> {
        let name = account.text("name");
        let mut jobs = self.0.lock().unwrap();
        let job = jobs
            .get_mut(&account.id)
            .filter(|job| job.running.is_some())
            .ok_or_else(|| format!("{name} is not running"))?;
        if let Some(mut running) = job.running.take() {
            job.lines = running.lines(SHOWN);
            running
                .kill()
                .map_err(|why| format!("{name} did not stop: {why}"))?;
        }
        job.state = "stopped";
        job.took = Some(now_ms() - job.since);
        drop(jobs);
        if let Ok(port) = account.text("port").parse()
            && !until(Duration::from_secs(3), || !answers(port))
        {
            return Err(format!("{name} stopped, but port {port} still answers"));
        }
        Ok(format!("{name} is stopped"))
    }

    pub fn state(&self, config: &Config) -> Vec<Value> {
        let accounts = config.accounts(JOB.id);
        let started = Instant::now();
        accounts
            .iter()
            .map(|account| {
                let port = account.text("port").parse::<u16>().ok();
                let open = port
                    .filter(|_| started.elapsed() < Duration::from_secs(2))
                    .map(answers);
                let jobs = self.0.lock().unwrap();
                let job = jobs.get(&account.id);
                json!({
                    "id": account.id,
                    "name": account.text("name"),
                    "server": account.text("kind") == "server",
                    "state": job.map_or("idle", |job| job.state),
                    "since": job.map(|job| job.since),
                    "took": job.and_then(|job| job.took),
                    "lines": job.map(|job| job.lines.clone()).unwrap_or_default(),
                    "port": port,
                    "open": open,
                    "web": port.is_some() || !account.text("address").is_empty(),
                })
            })
            .collect()
    }
}

fn account(config: &Config, service: &str, message: &Value) -> Result<Account, String> {
    let wanted = message["id"].as_str().or_else(|| message["name"].as_str());
    config
        .accounts(service)
        .into_iter()
        .find(|account| Some(account.id.as_str()) == wanted || Some(account.text("name")) == wanted)
        .ok_or_else(|| "That is no longer set up on the PC".to_owned())
}

pub fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let job = account(config, JOB.id, message)?;
    let running = |job: &Account| {
        JOBS.0
            .lock()
            .unwrap()
            .get(&job.id)
            .is_some_and(|job| job.running.is_some())
    };
    match message["act"].as_str().unwrap_or_default() {
        "job.start" => JOBS.start(&job),
        "job.stop" => JOBS.stop(&job),
        "job.restart" => {
            if running(&job) {
                JOBS.stop(&job)?;
            }
            JOBS.start(&job)
        }
        "job.toggle" => {
            if running(&job) {
                JOBS.stop(&job)
            } else {
                JOBS.start(&job)
            }
        }
        "job.open" => {
            let address = match job.text("address") {
                "" => format!(
                    "http://localhost:{}",
                    job.text("port")
                        .parse::<u16>()
                        .map_err(|_| "Give it a port or an address on the PC".to_owned())?
                ),
                address => address.to_owned(),
            };
            apps::open_link(&address)
        }
        other => Err(format!("unknown job action {other}")),
    }
    .map(Value::from)
}

pub fn open_project(config: &Config, message: &Value) -> Result<Value, String> {
    let project = account(config, PROJECT.id, message)?;
    folder(&project)?;
    let (name, path) = (project.text("name"), project.text("folder"));
    let (editor, terminal) = (project.text("editor"), project.text("terminal"));
    if editor.is_empty() && terminal.is_empty() {
        apps::execute(path)?;
        return Ok(format!("{name} is open in File Explorer").into());
    }
    if !editor.is_empty() {
        let program = found(editor).ok_or_else(|| format!("{editor} is no longer installed"))?;
        Command::new(program)
            .arg(path)
            .creation_flags(crate::actions::CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| format!("The editor did not start: {error}"))?;
    }
    if !terminal.is_empty() {
        let program =
            found(terminal).ok_or_else(|| format!("{terminal} is no longer installed"))?;
        let mut shell = Command::new(program);
        if terminal == "wt" {
            shell.args(["-d", path]);
        }
        shell
            .current_dir(path)
            .creation_flags(CREATE_NEW_CONSOLE.0)
            .spawn()
            .map_err(|error| format!("The terminal did not start: {error}"))?;
    }
    Ok(format!("{name} is opening").into())
}

pub fn projects(config: &Config) -> Vec<Value> {
    config
        .accounts(PROJECT.id)
        .iter()
        .map(|project| json!({"id": project.id, "name": project.text("name"), "folder": project.text("folder")}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn a_job_is_followed_to_its_end_and_a_server_can_be_stopped() {
        let folder = std::env::temp_dir().join(format!("slate-jobs-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        config
            .update(|settings| {
                for (id, command, port) in [
                    ("a", "echo built& exit 3", String::new()),
                    ("b", "ping -n 30 127.0.0.1", String::new()),
                    ("c", "echo never", port.to_string()),
                ] {
                    settings.services.entry("job".to_owned()).or_default().push(
                        crate::services::Entry {
                            id: id.to_owned(),
                            values: [
                                ("name", id),
                                ("command", command),
                                ("folder", folder.to_str().unwrap()),
                                ("port", &port),
                            ]
                            .map(|(key, value)| (key.to_owned(), value.to_owned()))
                            .into(),
                        },
                    );
                }
            })
            .unwrap();
        let send = |act: &str, id: &str| super::act(&config, &json!({"act": act, "id": id}));
        send("job.start", "a").unwrap();
        assert!(until(Duration::from_secs(10), || {
            JOBS.state(&config)[0]["state"] == "failed"
        }));
        assert_eq!(JOBS.state(&config)[0]["lines"], json!(["built"]));
        send("job.start", "b").unwrap();
        assert!(send("job.start", "b").is_err());
        assert_eq!(send("job.stop", "b").unwrap(), "b is stopped");
        assert!(send("job.stop", "b").is_err());
        assert!(
            send("job.start", "c")
                .unwrap_err()
                .contains("already answers")
        );
        assert!(send("job.start", "gone").is_err());
        std::fs::remove_dir_all(folder).ok();
    }
}
