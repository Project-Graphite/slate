use crate::hub::Hub;
use crate::wait::until;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

const OFF: &str = "Docker Desktop is not running";
const PIPE_BUSY: i32 = 231;
const SETTLE: Duration = Duration::from_secs(3);
const LAUNCH: Duration = Duration::from_secs(12);
const FIRST_SAMPLE: Duration = Duration::from_millis(250);
const LARGEST_REPLY: usize = 32 * 1024 * 1024;

pub struct Docker {
    pipe: String,
}

impl Default for Docker {
    fn default() -> Self {
        Self {
            pipe: r"\\.\pipe\docker_engine".to_owned(),
        }
    }
}

struct Target {
    id: String,
    name: String,
    state: String,
}

#[derive(Clone, Copy)]
struct Usage {
    cpu: u64,
    system: u64,
}

impl Docker {
    fn connect(&self) -> io::Result<File> {
        let mut pipe = None;
        until(Duration::from_secs(2), || {
            pipe = Some(OpenOptions::new().read(true).write(true).open(&self.pipe));
            !matches!(&pipe, Some(Err(error)) if error.raw_os_error() == Some(PIPE_BUSY))
        });
        pipe.expect("the pipe was tried at least once")
    }

    fn send(&self, method: &str, path: &str) -> Result<(u16, Vec<u8>), String> {
        let mut pipe = self.connect().map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => OFF.to_owned(),
            _ => format!("Docker did not answer: {error}"),
        })?;
        pipe.write_all(
            format!("{method} {path} HTTP/1.1\r\nHost: docker\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .and_then(|()| reply(&mut BufReader::new(pipe)))
        .map_err(|error| format!("Docker did not answer: {error}"))
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        let (status, body) = self.send("GET", path)?;
        if status != 200 {
            return Err(refusal(status, &body));
        }
        serde_json::from_slice(&body).map_err(|error| format!("Docker sent nonsense: {error}"))
    }

    fn list(&self) -> Result<Value, String> {
        self.get("/containers/json?all=1")
    }

    fn inspect(&self, id: &str) -> Result<Value, String> {
        self.get(&format!("/containers/{id}/json"))
    }

    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("docker", Duration::from_secs(2), || Some(self.state()))
    }

    fn state(&self) -> Value {
        match self.list() {
            Ok(list) => json!({"running": true, "installed": true, "projects": projects(&list)}),
            Err(why) => {
                let installed = desktop().is_some();
                json!({
                    "running": false,
                    "installed": installed,
                    "why": if installed { why } else { "Docker Desktop is not installed on this PC".to_owned() },
                })
            }
        }
    }

    pub fn run_stats(&self, hub: &Hub) -> ! {
        let mut before = HashMap::new();
        hub.collect("dockerstats", Duration::from_secs(2), move || {
            Some(self.stats(&mut before))
        })
    }

    fn stats(&self, before: &mut HashMap<String, Usage>) -> Value {
        if before.is_empty() {
            self.sample(before);
            thread::sleep(FIRST_SAMPLE);
        }
        self.sample(before)
    }

    fn sample(&self, before: &mut HashMap<String, Usage>) -> Value {
        let list = self.list().unwrap_or_default();
        let mut current = HashMap::new();
        let mut found = Map::new();
        for container in list.as_array().into_iter().flatten() {
            if container["State"] != "running" {
                continue;
            }
            let id = short(container["Id"].as_str().unwrap_or_default());
            let Ok(stats) = self.get(&format!(
                "/containers/{id}/stats?stream=false&one-shot=true"
            )) else {
                continue;
            };
            let number = |path: &str| stats.pointer(path).and_then(Value::as_u64);
            let now = Usage {
                cpu: number("/cpu_stats/cpu_usage/total_usage").unwrap_or_default(),
                system: number("/cpu_stats/system_cpu_usage").unwrap_or_default(),
            };
            let cpu = before.get(id).and_then(|then| {
                percent(*then, now, number("/cpu_stats/online_cpus").unwrap_or(1))
            });
            let cached = number("/memory_stats/stats/inactive_file")
                .or_else(|| number("/memory_stats/stats/total_inactive_file"))
                .unwrap_or_default();
            found.insert(
                id.to_owned(),
                json!({
                    "cpu": cpu,
                    "mb": number("/memory_stats/usage").unwrap_or_default().saturating_sub(cached) / 1_048_576,
                }),
            );
            current.insert(id.to_owned(), now);
        }
        *before = current;
        found.into()
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        match message["act"].as_str().unwrap_or_default() {
            "docker.launch" => self.launch().map(Value::from),
            "docker.logs" => self.logs(message),
            action @ ("docker.start" | "docker.stop" | "docker.restart" | "docker.pause"
            | "docker.unpause") => self
                .change(action.trim_start_matches("docker."), message)
                .map(Value::from),
            other => Err(format!("unknown action {other}")),
        }
    }

    fn launch(&self) -> Result<String, String> {
        let up = || {
            self.send("GET", "/_ping")
                .is_ok_and(|(status, _)| status == 200)
        };
        if up() {
            return Ok("Docker Desktop is already running".to_owned());
        }
        let exe = desktop().ok_or("Docker Desktop is not installed on this PC")?;
        std::process::Command::new(exe)
            .spawn()
            .map_err(|error| format!("Docker Desktop did not start: {error}"))?;
        Ok(if until(LAUNCH, up) {
            "Docker Desktop is running".to_owned()
        } else {
            "Docker Desktop is starting. Containers show up in a minute".to_owned()
        })
    }

    fn logs(&self, message: &Value) -> Result<Value, String> {
        let id = container_id(message)?;
        let count = message["lines"].as_u64().unwrap_or(100).clamp(1, 500);
        let about = self.inspect(id)?;
        let (status, body) = self.send(
            "GET",
            &format!("/containers/{id}/logs?stdout=1&stderr=1&tail={count}"),
        )?;
        if status != 200 {
            return Err(refusal(status, &body));
        }
        let tty = about["Config"]["Tty"] == true;
        Ok(json!({
            "name": name_of(&about),
            "lines": log_lines(&body, tty, count as usize),
        }))
    }

    fn targets(&self, message: &Value) -> Result<(String, Vec<Target>), String> {
        if let Some(project) = message["project"].as_str() {
            let targets = self
                .list()?
                .as_array()
                .into_iter()
                .flatten()
                .filter(|container| container["Labels"]["com.docker.compose.project"] == project)
                .map(|container| {
                    let id = short(container["Id"].as_str().unwrap_or_default());
                    Target {
                        id: id.to_owned(),
                        name: listed_name(container).to_owned(),
                        state: container["State"].as_str().unwrap_or_default().to_owned(),
                    }
                })
                .collect::<Vec<_>>();
            if targets.is_empty() {
                return Err(format!("There is no compose project called {project}"));
            }
            return Ok((project.to_owned(), targets));
        }
        let id = container_id(message)?;
        let about = self.inspect(id)?;
        let name = name_of(&about).to_owned();
        Ok((
            name.clone(),
            vec![Target {
                id: id.to_owned(),
                name,
                state: about["State"]["Status"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            }],
        ))
    }

    fn change(&self, verb: &str, message: &Value) -> Result<String, String> {
        let (label, targets) = self.targets(message)?;
        let whole = message["project"].is_string();
        let steps = targets
            .iter()
            .filter_map(|target| Some((target, step(verb, &target.state, whole)?)))
            .collect::<Vec<_>>();
        if steps.is_empty() {
            let all = |state: &str| targets.iter().all(|target| target.state == state);
            return match verb {
                "start" | "unpause" if all("running") => Ok(format!("{label} is already running")),
                "stop" => Ok(format!("{label} is already stopped")),
                "pause" if targets.iter().any(|target| target.state == "paused") => {
                    Ok(format!("{label} is already paused"))
                }
                "unpause" => Err(format!("{label} is not paused")),
                _ => Err(format!("{label} is not running")),
            };
        }
        let failures = thread::scope(|scope| {
            steps
                .iter()
                .map(|(target, step)| scope.spawn(move || self.apply(target, step)))
                .collect::<Vec<_>>()
                .into_iter()
                .filter_map(|running| running.join().expect("a container step finishes").err())
                .collect::<Vec<_>>()
        });
        let count = steps.len();
        if let Some(first) = failures.first() {
            return Err(if count == 1 {
                first.clone()
            } else {
                format!("{} of {count} failed. {first}", failures.len())
            });
        }
        let now = match verb {
            "stop" => "stopped",
            "restart" => "restarted",
            "pause" => "paused",
            _ => "running",
        };
        let link = match (verb, whole && count > 1) {
            ("restart", _) => "",
            (_, true) => "are ",
            (_, false) => "is ",
        };
        Ok(if whole {
            let containers = if count == 1 {
                "container"
            } else {
                "containers"
            };
            format!("{label}: {count} {containers} {link}{now}")
        } else {
            format!("{label} {link}{now}")
        })
    }

    fn apply(&self, target: &Target, step: &str) -> Result<(), String> {
        let Target { id, name, .. } = target;
        let started = |about: &Value| about["State"]["StartedAt"].clone();
        let before = started(&self.inspect(id)?);
        let grace = if matches!(step, "stop" | "restart") {
            "?t=8"
        } else {
            ""
        };
        let (status, body) = self.send("POST", &format!("/containers/{id}/{step}{grace}"))?;
        if !matches!(status, 204 | 304) {
            return Err(format!("{name}: {}", refusal(status, &body)));
        }
        until(SETTLE, || {
            self.inspect(id).is_ok_and(|about| {
                let state = about["State"]["Status"].as_str().unwrap_or_default();
                match step {
                    "stop" => !is_up(state),
                    "pause" => state == "paused",
                    "restart" => state == "running" && started(&about) != before,
                    _ => state == "running",
                }
            })
        })
        .then_some(())
        .ok_or_else(|| match step {
            "stop" => format!("{name} is still running"),
            "pause" => format!("{name} did not pause"),
            _ => format!("{name} is not staying up. Look at its log"),
        })
    }
}

pub fn reply(pipe: &mut impl BufRead) -> io::Result<(u16, Vec<u8>)> {
    fn line(pipe: &mut impl BufRead) -> io::Result<String> {
        let mut line = String::new();
        if pipe.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(line.trim_end().to_owned())
    }
    let status = line(pipe)?
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or(io::ErrorKind::InvalidData)?;
    let mut length = None;
    let mut chunked = false;
    loop {
        let header = line(pipe)?.to_ascii_lowercase();
        if header.is_empty() {
            break;
        }
        if let Some(value) = header.strip_prefix("content-length:") {
            length = value.trim().parse::<usize>().ok();
        }
        chunked |= header.starts_with("transfer-encoding:") && header.contains("chunked");
    }
    let too_large = || io::Error::new(io::ErrorKind::InvalidData, "The answer is too large");
    let mut body = Vec::new();
    if chunked {
        loop {
            let size = usize::from_str_radix(&line(pipe)?, 16)
                .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
            if size == 0 {
                break;
            }
            let start = body.len();
            if size > LARGEST_REPLY - start {
                return Err(too_large());
            }
            body.resize(start + size, 0);
            pipe.read_exact(&mut body[start..])?;
            line(pipe)?;
        }
    } else if let Some(length) = length {
        if length > LARGEST_REPLY {
            return Err(too_large());
        }
        body.resize(length, 0);
        pipe.read_exact(&mut body)?;
    } else if !matches!(status, 204 | 304) {
        pipe.by_ref()
            .take(LARGEST_REPLY as u64 + 1)
            .read_to_end(&mut body)?;
        if body.len() > LARGEST_REPLY {
            return Err(too_large());
        }
    }
    Ok((status, body))
}

fn refusal(status: u16, body: &[u8]) -> String {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|body| body["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("Docker refused ({status})"))
}

fn desktop() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("ProgramFiles")?).join(r"Docker\Docker\Docker Desktop.exe"))
        .filter(|exe| exe.is_file())
}

fn container_id(message: &Value) -> Result<&str, String> {
    message["container"]
        .as_str()
        .filter(|id| {
            !id.is_empty()
                && id.chars().all(|letter| {
                    letter.is_ascii_alphanumeric() || matches!(letter, '_' | '.' | '-')
                })
                && !id.starts_with('.')
        })
        .ok_or_else(|| "a container is needed".to_owned())
}

fn short(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

fn listed_name(container: &Value) -> &str {
    container["Names"][0]
        .as_str()
        .unwrap_or_default()
        .trim_start_matches('/')
}

fn name_of(about: &Value) -> &str {
    about["Name"]
        .as_str()
        .unwrap_or_default()
        .trim_start_matches('/')
}

fn is_up(state: &str) -> bool {
    matches!(state, "running" | "paused" | "restarting")
}

fn step(verb: &str, state: &str, whole: bool) -> Option<&'static str> {
    match verb {
        "start" if state == "paused" => Some("unpause"),
        "start" if !matches!(state, "running" | "restarting") => Some("start"),
        "stop" if is_up(state) => Some("stop"),
        "restart" if !whole || is_up(state) => Some("restart"),
        "pause" if state == "running" => Some("pause"),
        "unpause" if state == "paused" => Some("unpause"),
        _ => None,
    }
}

fn health(status: &str) -> Option<&'static str> {
    [
        ("(healthy)", "healthy"),
        ("(unhealthy)", "unhealthy"),
        ("(health: starting)", "starting"),
    ]
    .into_iter()
    .find_map(|(mark, health)| status.contains(mark).then_some(health))
}

fn ports(container: &Value) -> Vec<Value> {
    container["Ports"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|port| {
            Some((
                port["PublicPort"].as_u64()?,
                port["PrivatePort"].as_u64()?,
                port["Type"].as_str()?,
            ))
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|(host, inside, kind)| json!({"host": host, "container": inside, "kind": kind}))
        .collect()
}

fn projects(list: &Value) -> Vec<Value> {
    let mut projects = BTreeMap::<(bool, &str), BTreeMap<&str, Value>>::new();
    for container in list.as_array().into_iter().flatten() {
        let label = |key: &str| container["Labels"][key].as_str();
        let project = label("com.docker.compose.project").unwrap_or_default();
        let name = listed_name(container);
        let status = container["Status"].as_str().unwrap_or_default();
        projects
            .entry((project.is_empty(), project))
            .or_default()
            .insert(
                name,
                json!({
                    "id": short(container["Id"].as_str().unwrap_or_default()),
                    "name": name,
                    "service": label("com.docker.compose.service"),
                    "image": container["Image"].as_str().map(image_name),
                    "state": container["State"],
                    "status": status,
                    "health": health(status),
                    "ports": ports(container),
                }),
            );
    }
    projects
        .into_iter()
        .map(|((_, name), containers)| {
            json!({"name": name, "containers": containers.into_values().collect::<Vec<_>>()})
        })
        .collect()
}

fn image_name(image: &str) -> &str {
    match image.strip_prefix("sha256:") {
        Some(digest) => short(digest),
        None => image.split('@').next().unwrap_or(image),
    }
}

fn percent(before: Usage, now: Usage, cpus: u64) -> Option<f64> {
    let system = now
        .system
        .checked_sub(before.system)
        .filter(|used| *used > 0)?;
    let cpu = now.cpu.checked_sub(before.cpu)?;
    Some((cpu as f64 / system as f64 * cpus as f64 * 1_000.).round() / 10.)
}

fn log_lines(body: &[u8], tty: bool, count: usize) -> Vec<String> {
    let mut text = Vec::new();
    if tty {
        text.extend_from_slice(body);
    } else {
        let mut rest = body;
        while let Some((header, after)) = rest.split_first_chunk::<8>() {
            let size = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
            let (frame, next) = after.split_at(size.min(after.len()));
            text.extend_from_slice(frame);
            rest = next;
        }
    }
    let text = String::from_utf8_lossy(&text);
    let lines = text.lines().map(plain).collect::<Vec<_>>();
    lines[lines.len().saturating_sub(count)..].to_vec()
}

fn plain(line: &str) -> String {
    let mut letters = line.chars();
    let mut clean = String::new();
    while let Some(letter) = letters.next() {
        if letter == '\u{1b}' {
            if letters.next() == Some('[') {
                letters.find(|letter| ('@'..='~').contains(letter));
            }
        } else if letter == '\t' || !letter.is_control() {
            clean.push(letter);
        }
    }
    clean.chars().take(500).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE};
    use windows::core::HSTRING;

    type States = Arc<Mutex<BTreeMap<&'static str, (&'static str, u32)>>>;

    fn instance(name: &str) -> File {
        let handle = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(name),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE,
                16,
                65_536,
                65_536,
                0,
                None,
            )
        };
        assert!(!handle.is_invalid());
        File::from(unsafe { OwnedHandle::from_raw_handle(handle.0) })
    }

    fn engine(states: States) -> Docker {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let pipe = format!(
            r"\\.\pipe\slate-docker-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let mut waiting = instance(&pipe);
        let name = pipe.clone();
        thread::spawn(move || {
            loop {
                let handle = std::os::windows::io::AsRawHandle::as_raw_handle(&waiting);
                let _ = unsafe { ConnectNamedPipe(HANDLE(handle), None) };
                let mut client = std::mem::replace(&mut waiting, instance(&name));
                let mut reader = BufReader::new(&client);
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                let mut header = String::new();
                while header != "\r\n" {
                    header.clear();
                    reader.read_line(&mut header).unwrap();
                }
                let (status, body) = answer(&states, &request);
                client
                    .write_all(
                        format!(
                            "HTTP/1.1 {status} x\r\nTransfer-Encoding: chunked\r\n\r\n{}",
                            if body.is_empty() {
                                "0\r\n\r\n".to_owned()
                            } else {
                                format!("{:x}\r\n{body}\r\n0\r\n\r\n", body.len())
                            }
                        )
                        .as_bytes(),
                    )
                    .unwrap();
                client.sync_all().unwrap();
            }
        });
        Docker { pipe }
    }

    fn answer(states: &States, request: &str) -> (u16, String) {
        let mut states = states.lock().unwrap();
        let path = request.split(' ').nth(1).unwrap();
        let path = path.split('?').next().unwrap();
        let mut parts = path.split('/').skip(2);
        let (id, what) = (parts.next().unwrap(), parts.next().unwrap_or_default());
        if id == "json" {
            let list = states
                .iter()
                .map(|(id, (state, _))| {
                    json!({
                        "Id": id,
                        "Names": [format!("/shop-{id}-1")],
                        "State": state,
                        "Labels": {"com.docker.compose.project": "shop"},
                    })
                })
                .collect::<Value>();
            return (200, list.to_string());
        }
        let Some(container) = states.get_mut(id) else {
            return (404, json!({"message": "No such container"}).to_string());
        };
        match what {
            "json" => (
                200,
                json!({
                    "Name": format!("/shop-{id}-1"),
                    "Config": {"Tty": false},
                    "State": {"Status": container.0, "StartedAt": container.1},
                })
                .to_string(),
            ),
            "logs" => (200, "\u{1}\0\0\0\0\0\0\u{6}ready\n".to_owned()),
            "start" | "restart" | "unpause" => {
                *container = ("running", container.1 + 1);
                (204, String::new())
            }
            "stop" => {
                container.0 = "exited";
                (204, String::new())
            }
            "pause" => {
                container.0 = "paused";
                (204, String::new())
            }
            _ => (500, String::new()),
        }
    }

    #[test]
    fn a_project_is_stopped_started_and_read_back() {
        let states: States = Arc::new(Mutex::new(BTreeMap::from([
            ("db", ("running", 1)),
            ("web", ("paused", 1)),
        ])));
        let docker = engine(states.clone());
        let act = |action: &str, key: &str, value: &str| {
            docker.act(&json!({"act": action, key: value, "id": 7}))
        };
        assert_eq!(
            act("docker.stop", "project", "shop").unwrap(),
            "shop: 2 containers are stopped"
        );
        assert_eq!(
            act("docker.stop", "project", "shop").unwrap(),
            "shop is already stopped"
        );
        assert_eq!(
            act("docker.start", "container", "db").unwrap(),
            "shop-db-1 is running"
        );
        assert_eq!(
            act("docker.restart", "project", "shop").unwrap(),
            "shop: 1 container restarted"
        );
        assert_eq!(states.lock().unwrap()["web"].0, "exited");
        assert_eq!(
            act("docker.pause", "container", "web").unwrap_err(),
            "shop-web-1 is not running"
        );
        assert_eq!(
            act("docker.logs", "container", "db").unwrap(),
            json!({"name": "shop-db-1", "lines": ["ready"]})
        );
        assert_eq!(
            act("docker.stop", "container", "gone").unwrap_err(),
            "No such container"
        );
        assert!(act("docker.stop", "container", "../x").is_err());
        assert!(act("docker.stop", "project", "other").is_err());
        assert!(act("docker.remove", "container", "db").is_err());
    }

    #[test]
    fn an_answer_that_never_ends_is_cut_off() {
        let endless =
            b"HTTP/1.1 200 OK\r\n\r\n".chain(io::repeat(0).take(LARGEST_REPLY as u64 + 1));
        assert!(reply(&mut BufReader::new(endless)).is_err());
        for huge in [
            "HTTP/1.1 200 OK\r\nContent-Length: 999999999999\r\n\r\n",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffff\r\n",
        ] {
            let why = reply(&mut huge.as_bytes()).unwrap_err();
            assert_eq!(why.kind(), io::ErrorKind::InvalidData, "{huge}");
        }
    }

    #[test]
    fn a_missing_pipe_says_docker_is_not_running() {
        let docker = Docker {
            pipe: r"\\.\pipe\slate-docker-test-nobody".to_owned(),
        };
        assert_eq!(docker.list().unwrap_err(), OFF);
        assert_eq!(docker.state()["running"], false);
        assert_eq!(docker.stats(&mut HashMap::new()), json!({}));
    }

    #[test]
    fn containers_are_grouped_by_project_with_health_and_published_ports() {
        let found = projects(&json!([
            {"Id": "b".repeat(64), "Names": ["/alone"], "Image": "redis@sha256:abc", "State": "exited", "Status": "Exited (0) 2 days ago", "Ports": []},
            {"Id": "a".repeat(64), "Names": ["/shop-web-1"], "Image": "shop-web", "State": "running", "Status": "Up 3 hours (healthy)",
             "Labels": {"com.docker.compose.project": "shop", "com.docker.compose.service": "web"},
             "Ports": [
                {"IP": "0.0.0.0", "PrivatePort": 80, "PublicPort": 8080, "Type": "tcp"},
                {"IP": "::", "PrivatePort": 80, "PublicPort": 8080, "Type": "tcp"},
                {"PrivatePort": 9000, "Type": "tcp"},
             ]},
        ]));
        assert_eq!(found[0]["name"], "shop");
        let web = &found[0]["containers"][0];
        assert_eq!(web["id"], "a".repeat(12));
        assert_eq!(web["health"], "healthy");
        assert_eq!(
            web["ports"],
            json!([{"host": 8080, "container": 80, "kind": "tcp"}])
        );
        assert_eq!(found[1]["name"], "");
        assert_eq!(found[1]["containers"][0]["image"], "redis");
        assert_eq!(found[1]["containers"][0]["health"], Value::Null);
    }

    #[test]
    fn processor_use_counts_every_core_and_log_colours_are_dropped() {
        let before = Usage {
            cpu: 100,
            system: 1_000,
        };
        let now = Usage {
            cpu: 200,
            system: 2_000,
        };
        assert_eq!(percent(before, now, 8), Some(80.));
        assert_eq!(percent(now, now, 8), None);
        assert_eq!(
            log_lines(b"\x1b[31mred\x1b[0m\r\nnext\n", true, 1),
            ["next"]
        );
        assert_eq!(log_lines(b"\x1b[31mred\x1b[0m\r\n", true, 5), ["red"]);
    }

    #[test]
    #[ignore = "reads this PC's Docker"]
    fn show_the_containers() {
        let docker = Docker::default();
        let state = docker.state();
        println!("{state:#}");
        println!("{:#}", docker.stats(&mut HashMap::new()));
        if let Some(id) = state["projects"][0]["containers"][0]["id"].as_str() {
            let logs = docker.logs(&json!({"container": id, "lines": 3})).unwrap();
            println!("{} log lines", logs["lines"].as_array().unwrap().len());
        }
    }
}
