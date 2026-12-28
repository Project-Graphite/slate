use super::gate::SECONDS;
use super::ordered::Node;
use super::settings::{FILE, Settings};
use crate::common;
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, io};

const TOML_HEADER: &str = "[mcp_servers.slate]";
const EXTENSION_MARK: &str = "slate-approvals";

const AGENTS: [(&str, &str); 8] = [
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("codex-ask", "Codex questions"),
    ("cursor", "Cursor"),
    ("copilot", "Copilot CLI"),
    ("pi", "Pi"),
    ("gentle", "Gentle Shell"),
    ("workbuddy", "WorkBuddy"),
];

#[derive(Clone)]
pub struct Places {
    home: PathBuf,
    real: bool,
}

impl Places {
    pub fn real() -> Self {
        Self {
            home: env::var_os("USERPROFILE").unwrap_or_default().into(),
            real: true,
        }
    }

    #[cfg(test)]
    pub fn made_up(home: PathBuf) -> Self {
        Self { home, real: false }
    }

    fn set_or(&self, variable: &str, otherwise: PathBuf) -> PathBuf {
        env::var_os(variable)
            .filter(|value| self.real && !value.is_empty())
            .map_or(otherwise, PathBuf::from)
    }

    fn folder(&self, agent: &str) -> Option<PathBuf> {
        let home = &self.home;
        Some(match agent {
            "claude" => self.set_or("CLAUDE_CONFIG_DIR", home.join(".claude")),
            "codex" | "codex-ask" => self.set_or("CODEX_HOME", home.join(".codex")),
            "cursor" => home.join(".cursor"),
            "copilot" => self.set_or("COPILOT_HOME", home.join(".copilot")),
            "pi" => self.set_or("PI_CODING_AGENT_DIR", home.join(r".pi\agent")),
            "gentle" => home.join(r".gentle-shell\agent"),
            "workbuddy" => home.join(".workbuddy"),
            _ => return None,
        })
    }
}

pub struct Run {
    pub exe: String,
    pub data: String,
}

fn file(agent: &str) -> &'static str {
    match agent {
        "claude" | "workbuddy" => "settings.json",
        "codex" | "cursor" => "hooks.json",
        "codex-ask" => "config.toml",
        "copilot" => "hooks/slate.json",
        "pi" | "gentle" => "extensions/slate-approvals.ts",
        _ => "",
    }
}

fn events(agent: &str) -> &'static [&'static str] {
    match agent {
        "claude" => &[
            "PermissionRequest",
            "PostToolUse",
            "Stop",
            "UserPromptSubmit",
        ],
        "codex" => &["PermissionRequest"],
        "workbuddy" => &["PermissionRequest", "Elicitation"],
        "cursor" => &["beforeShellExecution", "beforeMCPExecution"],
        "copilot" => &["permissionRequest"],
        _ => &[],
    }
}

fn grouped(agent: &str) -> bool {
    matches!(agent, "claude" | "codex" | "workbuddy")
}

fn quoted(exe: &str) -> String {
    if exe.contains(' ') {
        format!("\"{exe}\"")
    } else {
        exe.to_owned()
    }
}

fn entry(agent: &str, event: &str, run: &Run, seconds: u64, linux: bool) -> Value {
    let Run { exe, data } = run;
    let short = matches!(event, "PostToolUse" | "UserPromptSubmit");
    let timeout = if short { 10 } else { seconds + 15 };
    let handler = match agent {
        "claude" => {
            json!({"type": "command", "command": exe, "args": ["hook", agent, data], "timeout": timeout})
        }
        "copilot" => {
            json!({"type": "command", "exec": exe, "args": ["hook", agent, data], "timeoutSec": timeout})
        }
        "cursor" if !linux => json!({"command": format!(
            "$b = [Console]::In.ReadToEnd(); if (-not $b) {{ $b = $input -join ' ' }}; \
             $OutputEncoding = [Text.UTF8Encoding]::new($false); [Console]::OutputEncoding = $OutputEncoding; \
             $b | & '{}' hook cursor '{}' | Out-String; exit 0",
            exe.replace('\'', "''"),
            data.replace('\'', "''")
        ), "timeout": timeout}),
        "cursor" => {
            json!({"command": format!("{} hook cursor {}", quoted(exe), quoted(data)), "timeout": timeout})
        }
        _ => {
            json!({"type": "command", "command": format!("{} hook {agent} {}", quoted(exe), quoted(data)), "timeout": timeout})
        }
    };
    if !grouped(agent) {
        handler
    } else if matches!(event, "Stop" | "UserPromptSubmit") {
        json!({"hooks": [handler]})
    } else {
        json!({"matcher": "*", "hooks": [handler]})
    }
}

fn calls_slate(text: &str) -> bool {
    let text = text.to_lowercase();
    (text.contains("slate.exe") || text.contains("slate-agents")) && text.contains("hook")
}

fn ours(handler: &Node) -> bool {
    calls_slate(&serde_json::to_string(handler).unwrap_or_default())
}

fn mentions_ours(agent: &str, text: &str) -> bool {
    match agent {
        "codex-ask" => calls_slate(&server(text)),
        "pi" | "gentle" => text.contains(EXTENSION_MARK),
        _ => calls_slate(text),
    }
}

fn strip(list: &mut Vec<Node>, grouped: bool) {
    if !grouped {
        list.retain(|handler| !ours(handler));
        return;
    }
    list.retain_mut(|group| {
        let Node::Map(fields) = group else {
            return true;
        };
        let Some((_, Node::List(handlers))) = fields.iter_mut().find(|(name, _)| name == "hooks")
        else {
            return true;
        };
        let before = handlers.len();
        handlers.retain(|handler| !ours(handler));
        before == handlers.len() || !handlers.is_empty()
    });
}

fn parse(text: &str) -> Result<Node, String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Node::Map(Vec::new()));
    }
    serde_json::from_str(text)
        .map_err(|_| "invalid JSON, so Slate left the file unchanged".to_owned())
}

pub fn change(agent: &str, text: &str, install: Option<(&Run, u64, bool)>) -> Result<Node, String> {
    let Node::Map(mut root) = parse(text)? else {
        return Err("not a JSON object, so Slate left the file unchanged".to_owned());
    };
    let odd = "unrecognised hook format, so Slate left the file unchanged";
    let had = root.iter().any(|(name, _)| name == "hooks");
    if !had {
        root.push(("hooks".to_owned(), Node::Map(Vec::new())));
    }
    let mut emptied = false;
    for (name, value) in &mut root {
        if name != "hooks" {
            continue;
        }
        let Node::Map(hooks) = value else {
            return Err(odd.to_owned());
        };
        for event in events(agent) {
            if !hooks.iter().any(|(name, _)| name == event) {
                if install.is_none() {
                    continue;
                }
                hooks.push(((*event).to_owned(), Node::List(Vec::new())));
            }
            let Some(at) = hooks.iter().position(|(name, _)| name == event) else {
                continue;
            };
            let Node::List(list) = &mut hooks[at].1 else {
                return Err(odd.to_owned());
            };
            let before = list.len();
            strip(list, grouped(agent));
            if let Some((run, seconds, linux)) = install {
                list.push(entry(agent, event, run, seconds, linux).into());
            } else if before > 0 && list.is_empty() {
                hooks.remove(at);
                emptied = true;
            }
        }
        emptied = emptied && hooks.is_empty();
    }
    if install.is_none() && (emptied || !had) {
        root.retain(|(name, _)| name != "hooks");
    }
    if install.is_some()
        && matches!(agent, "cursor" | "copilot")
        && !root.iter().any(|(name, _)| name == "version")
    {
        root.insert(0, ("version".to_owned(), json!(1).into()));
    }
    Ok(Node::Map(root))
}

fn split_server(text: &str) -> (String, String) {
    let mut inside = false;
    text.split_inclusive('\n').partition(|line| {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == TOML_HEADER;
        }
        inside
    })
}

fn server(text: &str) -> String {
    split_server(text).0
}

fn without_server(text: &str) -> String {
    let (ours, mut kept) = split_server(text);
    if !calls_slate(&ours) {
        return text.to_owned();
    }
    if kept.len() < text.len() {
        kept.truncate(kept.trim_end().len());
        if !kept.is_empty() {
            kept.push('\n');
        }
    }
    kept
}

fn extension(agent: &str, run: &Run) -> String {
    format!(
        r#"import {{ spawn }} from "node:child_process";
const EXTENSION = "{EXTENSION_MARK}";
const SLATE = {exe};
const DATA = {data};
const TOOLS = new Set(["bash", "write", "edit"]);
function ask(body: string, signal: any): Promise<any> {{
  return new Promise((resolve) => {{
    const child = spawn(SLATE, ["hook", "{agent}", DATA], {{ windowsHide: true, signal }});
    let out = "";
    child.stdout.on("data", (chunk) => {{ out += chunk; }});
    child.on("error", () => resolve(undefined));
    child.on("close", () => resolve(out ? JSON.parse(out) : undefined));
    child.stdin.on("error", () => resolve(undefined));
    child.stdin.end(body);
  }});
}}
export default function (pi: any) {{
  pi.on("tool_call", async (event: any, ctx: any) => {{
    if (!TOOLS.has(event.toolName)) return;
    const answer = await ask(JSON.stringify({{
      session_id: "",
      cwd: process.cwd(),
      tool_name: event.toolName,
      tool_input: event.input,
    }}), ctx?.signal);
    if (answer?.block === true) return answer;
  }});
}}
"#,
        exe = Value::from(run.exe.as_str()),
        data = Value::from(run.data.as_str()),
    )
}

fn pretty(node: &Node) -> Result<String, String> {
    serde_json::to_string_pretty(node)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}

pub fn added(
    agent: &str,
    text: &str,
    run: &Run,
    seconds: u64,
    linux: bool,
) -> Result<String, String> {
    match agent {
        "codex-ask" if text.contains(TOML_HEADER) && !calls_slate(&server(text)) => {
            Err("a server named slate already exists, so Slate left the file unchanged".to_owned())
        }
        "codex-ask" => {
            let mut kept = without_server(text);
            if !kept.is_empty() {
                kept.push('\n');
            }
            Ok(format!(
                "{kept}{TOML_HEADER}\ncommand = {}\nargs = [\"hook\", \"ask\", {}]\ntool_timeout_sec = 60\n",
                Value::from(run.exe.as_str()),
                Value::from(run.data.as_str())
            ))
        }
        "pi" | "gentle" if !text.is_empty() && !text.contains(EXTENSION_MARK) => {
            Err("not a Slate file, so Slate left it unchanged".to_owned())
        }
        "pi" | "gentle" => Ok(extension(agent, run)),
        _ => pretty(&change(agent, text, Some((run, seconds, linux)))?),
    }
}

pub fn removed(agent: &str, text: &str, backup: Option<&str>) -> Result<Option<String>, String> {
    let left = match agent {
        "pi" | "gentle" => {
            return Ok((!text.contains(EXTENSION_MARK)).then(|| text.to_owned()));
        }
        "codex-ask" => without_server(text),
        _ => {
            let node = change(agent, text, None)?;
            if let Some(backup) = backup
                && parse(backup).is_ok_and(|before| before == node)
            {
                return Ok(Some(backup.to_owned()));
            }
            if node == Node::Map(Vec::new())
                || matches!(agent, "copilot" | "cursor")
                    && node == Node::from(json!({"version": 1}))
            {
                String::new()
            } else {
                pretty(&node)?
            }
        }
    };
    Ok(match backup {
        Some(backup) if backup.trim_end() == left.trim_end() => Some(backup.to_owned()),
        None if left.is_empty() => None,
        _ => Some(left),
    })
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{} cannot be read: {error}", path.display())),
    }
}

fn in_linux(path: &Path) -> bool {
    path.to_string_lossy().starts_with(r"\\wsl")
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if in_linux(path) || path.is_symlink() {
        fs::write(path, text)
    } else {
        common::write(path, text.as_bytes())
    }
}

fn backup_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".slate.bak");
    name.into()
}

pub fn put(agent: &str, path: &Path, run: &Run, seconds: u64) -> Result<(), String> {
    let at = |why: String| format!("{}: {why}", path.display());
    let before = read(path)?.unwrap_or_default();
    let next = added(agent, &before, run, seconds, in_linux(path)).map_err(at)?;
    if next == before {
        return Ok(());
    }
    if !before.is_empty() && !mentions_ours(agent, &before) {
        write(&backup_of(path), &before).map_err(|error| at(error.to_string()))?;
    }
    write(path, &next).map_err(|error| at(error.to_string()))?;
    if read(path)?.as_deref() != Some(next.as_str()) {
        return Err(at("the change wasn't saved".to_owned()));
    }
    Ok(())
}

pub fn take(agent: &str, path: &Path) -> Result<(), String> {
    let at = |why: String| format!("{}: {why}", path.display());
    let Some(text) = read(path)? else {
        return Ok(());
    };
    let backup = read(&backup_of(path))?;
    if mentions_ours(agent, &text) {
        match removed(agent, &text, backup.as_deref()).map_err(at)? {
            Some(next) if next == text => {}
            Some(next) => write(path, &next).map_err(|error| at(error.to_string()))?,
            None => fs::remove_file(path).map_err(|error| at(error.to_string()))?,
        }
    }
    if backup.is_some() {
        fs::remove_file(backup_of(path)).map_err(|error| at(error.to_string()))?;
    }
    Ok(())
}

fn take_if_reached(agent: &str, path: &Path) -> Result<(), String> {
    if in_linux(path) && !path.parent().is_some_and(Path::is_dir) {
        return Err(format!(
            "Start the Linux distribution first, so Slate can reach {}",
            path.display()
        ));
    }
    take(agent, path)
}

fn beacon_in(folder: &Path, agent: &str) -> bool {
    let has = |path: &Path| fs::read_to_string(path).is_ok_and(|text| text.contains("beacon-hook"));
    match agent {
        "claude" | "codex" => has(&folder.join(file(agent))),
        "copilot" => fs::read_dir(folder.join("hooks"))
            .into_iter()
            .flatten()
            .flatten()
            .any(|entry| has(&entry.path())),
        _ => false,
    }
}

pub fn beacon_answers(places: &Places, agent: &str) -> bool {
    places
        .folder(agent)
        .is_some_and(|folder| beacon_in(&folder, agent))
}

fn distro_folders(agent: &str) -> Vec<PathBuf> {
    let Ok(output) = Command::new("wsl.exe")
        .args(["--list", "--running", "--quiet"])
        .creation_flags(crate::common::NO_WINDOW)
        .output()
    else {
        return Vec::new();
    };
    let listed = output
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect::<Vec<_>>();
    String::from_utf16_lossy(&listed)
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .flat_map(|name| {
            let root = PathBuf::from(format!(r"\\wsl.localhost\{name}"));
            fs::read_dir(root.join("home"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .chain([root.join("root")])
                .map(|home| home.join(format!(".{agent}")))
                .filter(|folder| folder.is_dir())
                .collect::<Vec<_>>()
        })
        .collect()
}

fn from_linux(exe: &str) -> String {
    match exe.split_once(":/") {
        Some((drive, rest)) => format!("/mnt/{}/{rest}", drive.to_lowercase()),
        None => exe.to_owned(),
    }
}

fn targets(places: &Places, agent: &str, base: &Path, run: &Run) -> Vec<(PathBuf, Run)> {
    let mut targets = vec![(
        base.join(file(agent)),
        Run {
            exe: run.exe.clone(),
            data: run.data.clone(),
        },
    )];
    if places.real && matches!(agent, "claude" | "cursor") {
        for distro in distro_folders(agent) {
            targets.push((
                distro.join(file(agent)),
                Run {
                    exe: from_linux(&run.exe),
                    data: run.data.clone(),
                },
            ));
        }
    }
    targets
}

pub fn apply(folder: &Path, places: &Places, exe: &Path, on: bool) -> Vec<String> {
    let mut settings = match Settings::read(folder) {
        Ok(settings) => settings,
        Err(error) => return vec![format!("Approval hooks not changed: {error}")],
    };
    let slashed = |path: &Path| path.to_string_lossy().replace('\\', "/");
    let run = Run {
        exe: slashed(exe),
        data: slashed(folder),
    };
    let mut problems = Vec::new();
    for (id, name) in AGENTS {
        let Some(base) = places.folder(id) else {
            continue;
        };
        let targets = targets(places, id, &base, &run);
        let wanted = on && base.is_dir() && !beacon_in(&base, id);
        let mut stale = settings
            .files
            .remove(id)
            .unwrap_or_default()
            .into_iter()
            .map(PathBuf::from)
            .collect::<Vec<_>>();
        stale.extend(targets.iter().map(|(path, _)| path.clone()));
        stale.sort();
        stale.dedup();
        if wanted {
            stale.retain(|path| targets.iter().all(|(target, _)| target != path));
        }
        let mut files = Vec::new();
        for path in stale {
            if let Err(why) = take_if_reached(id, &path) {
                problems.push(format!("A {name} hook is still installed. {why}"));
                files.push(path.display().to_string());
            }
        }
        for (path, run) in targets.iter().filter(|_| wanted) {
            match put(id, path, run, SECONDS) {
                Ok(()) => files.push(path.display().to_string()),
                Err(why) => problems.push(format!("{name}: {why}")),
            }
        }
        if !files.is_empty() {
            settings.files.insert(id.to_owned(), files);
        }
    }
    if !on {
        settings.remembered.clear();
    }
    if (settings != Settings::default() || folder.join(FILE).exists())
        && let Err(error) = settings.write(folder)
    {
        problems.push(format!("The approval settings were not saved: {error}"));
    }
    problems
}
