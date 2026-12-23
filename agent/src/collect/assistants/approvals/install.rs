use super::ordered::Node;
use super::settings::Settings;
use crate::config;
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, io};

const TOML_HEADER: &str = "[mcp_servers.slate]";
const EXTENSION_MARK: &str = "slate-approvals";

const AGENTS: [(&str, &str, &str); 10] = [
    (
        "claude",
        "Claude Code",
        "Permission requests, questions, plans and, if you want, a reply when a turn ends",
    ),
    (
        "codex",
        "Codex",
        "Permission requests. Codex asks you once to trust a new hook: open /hooks in Codex",
    ),
    (
        "codex-ask",
        "Codex questions",
        "Gives Codex a tool that asks one question on the device",
    ),
    (
        "cursor",
        "Cursor",
        "Shell commands and MCP calls before they run",
    ),
    ("copilot", "Copilot CLI", "Permission requests"),
    (
        "pi",
        "Pi",
        "Commands, edits and new files. Slate adds its own extension file",
    ),
    (
        "gentle",
        "Gentle Shell",
        "Commands, edits and new files. Slate adds its own extension file",
    ),
    (
        "workbuddy",
        "WorkBuddy",
        "Permission requests and questions",
    ),
    (
        "opencode",
        "OpenCode",
        "Permission requests and questions, from OpenCode's own background service. No file changes",
    ),
    (
        "vibe",
        "Mistral Vibe",
        "Permission requests and questions, from Vibe's own local server. No file changes",
    ),
];

pub fn home() -> PathBuf {
    PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default())
}

fn set_or(variable: &str, otherwise: PathBuf) -> PathBuf {
    env::var_os(variable)
        .filter(|value| !value.is_empty())
        .map_or(otherwise, PathBuf::from)
}

fn folder(agent: &str) -> Option<PathBuf> {
    let home = home();
    Some(match agent {
        "claude" => set_or("CLAUDE_CONFIG_DIR", home.join(".claude")),
        "codex" | "codex-ask" => set_or("CODEX_HOME", home.join(".codex")),
        "cursor" => home.join(".cursor"),
        "copilot" => set_or("COPILOT_HOME", home.join(".copilot")),
        "pi" => set_or("PI_CODING_AGENT_DIR", home.join(r".pi\agent")),
        "gentle" => home.join(r".gentle-shell\agent"),
        "workbuddy" => home.join(".workbuddy"),
        _ => return None,
    })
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

fn entry(agent: &str, event: &str, exe: &str, seconds: u64, linux: bool) -> Value {
    let short = matches!(event, "PostToolUse" | "UserPromptSubmit");
    let timeout = if short { 10 } else { seconds + 15 };
    let handler = match agent {
        "claude" => {
            json!({"type": "command", "command": exe, "args": ["hook", agent], "timeout": timeout})
        }
        "copilot" => {
            json!({"type": "command", "exec": exe, "args": ["hook", agent], "timeoutSec": timeout})
        }
        "cursor" if !linux => json!({"command": format!(
            "$b = [Console]::In.ReadToEnd(); if (-not $b) {{ $b = $input -join ' ' }}; \
             $OutputEncoding = [Text.UTF8Encoding]::new($false); [Console]::OutputEncoding = $OutputEncoding; \
             $b | & '{}' hook cursor | Out-String; exit 0",
            exe.replace('\'', "''")
        ), "timeout": timeout}),
        "cursor" => json!({"command": format!("{} hook cursor", quoted(exe)), "timeout": timeout}),
        _ => {
            json!({"type": "command", "command": format!("{} hook {agent}", quoted(exe)), "timeout": timeout})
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

fn ours(handler: &Node) -> bool {
    let text = serde_json::to_string(handler)
        .unwrap_or_default()
        .to_lowercase();
    text.contains("slate.exe") && text.contains("hook")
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
        .map_err(|_| "it is not plain JSON, so Slate left it alone".to_owned())
}

pub fn change(agent: &str, text: &str, install: Option<(&str, u64, bool)>) -> Result<Node, String> {
    let Node::Map(mut root) = parse(text)? else {
        return Err("it is not a JSON object, so Slate left it alone".to_owned());
    };
    let odd = "its hooks are not in the usual shape, so Slate left it alone";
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
            if let Some((exe, seconds, linux)) = install {
                list.push(entry(agent, event, exe, seconds, linux).into());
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

fn without_server(text: &str) -> String {
    let mut inside = false;
    let mut kept = text
        .split_inclusive('\n')
        .filter(|line| {
            let line = line.trim();
            if line.starts_with('[') {
                inside = line == TOML_HEADER;
            }
            !inside
        })
        .collect::<String>();
    if kept.len() < text.len() {
        kept.truncate(kept.trim_end().len());
        if !kept.is_empty() {
            kept.push('\n');
        }
    }
    kept
}

fn extension(agent: &str, exe: &str) -> String {
    format!(
        r#"import {{ spawn }} from "node:child_process";
const EXTENSION = "{EXTENSION_MARK}";
const SLATE = {exe};
const TOOLS = new Set(["bash", "write", "edit"]);
function ask(body: string, signal: any): Promise<any> {{
  return new Promise((resolve) => {{
    const child = spawn(SLATE, ["hook", "{agent}"], {{ windowsHide: true, signal }});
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
        exe = Value::from(exe),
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
    exe: &str,
    seconds: u64,
    linux: bool,
) -> Result<String, String> {
    match agent {
        "codex-ask" => {
            let mut kept = without_server(text);
            if !kept.is_empty() {
                kept.push('\n');
            }
            Ok(format!(
                "{kept}{TOML_HEADER}\ncommand = {}\nargs = [\"hook\", \"ask\"]\ntool_timeout_sec = 60\n",
                Value::from(exe)
            ))
        }
        "pi" | "gentle" if !text.is_empty() && !text.contains(EXTENSION_MARK) => {
            Err("it is not Slate's file, so Slate left it alone".to_owned())
        }
        "pi" | "gentle" => Ok(extension(agent, exe)),
        _ => pretty(&change(agent, text, Some((exe, seconds, linux)))?),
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
        config::write(path, text.as_bytes())
    }
}

fn backup_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".slate.bak");
    name.into()
}

pub fn put(agent: &str, path: &Path, exe: &str, seconds: u64) -> Result<(), String> {
    let at = |why: String| format!("{}: {why}", path.display());
    let before = read(path)?.unwrap_or_default();
    let next = added(agent, &before, exe, seconds, in_linux(path)).map_err(at)?;
    let fresh = !before.to_lowercase().contains("slate.exe");
    if !before.is_empty() && fresh {
        write(&backup_of(path), &before).map_err(|error| at(error.to_string()))?;
    }
    write(path, &next).map_err(|error| at(error.to_string()))?;
    if read(path)?.as_deref() != Some(next.as_str()) {
        return Err(at("the change did not stay".to_owned()));
    }
    Ok(())
}

pub fn take(agent: &str, path: &Path) -> Result<(), String> {
    let at = |why: String| format!("{}: {why}", path.display());
    let Some(text) = read(path)? else {
        return Ok(());
    };
    let backup = read(&backup_of(path))?;
    match removed(agent, &text, backup.as_deref()).map_err(at)? {
        Some(next) if next == text => {}
        Some(next) => write(path, &next).map_err(|error| at(error.to_string()))?,
        None => fs::remove_file(path).map_err(|error| at(error.to_string()))?,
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

pub fn disconnect(folder_of_slate: &Path) -> Vec<String> {
    let mut settings = match Settings::read(folder_of_slate) {
        Ok(settings) => settings,
        Err(error) => return vec![format!("Slate's approval hooks were not removed: {error}")],
    };
    if settings.agents.is_empty() {
        return Vec::new();
    }
    let mut left = Vec::new();
    for (id, agent) in &mut settings.agents {
        agent.on = false;
        agent
            .files
            .retain(|path| match take_if_reached(id, Path::new(path)) {
                Ok(()) => false,
                Err(why) => {
                    left.push(format!("A Slate approval hook stays. {why}"));
                    true
                }
            });
    }
    if let Err(error) = settings.write(folder_of_slate) {
        left.push(format!("Slate's approval settings were not saved: {error}"));
    }
    left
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

pub fn beacon_answers(agent: &str) -> bool {
    folder(agent).is_some_and(|folder| beacon_in(&folder, agent))
}

fn distro_folders(agent: &str) -> Vec<PathBuf> {
    let Ok(output) = Command::new("wsl.exe")
        .args(["--list", "--running", "--quiet"])
        .creation_flags(crate::actions::CREATE_NO_WINDOW)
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

fn this_exe() -> Result<String, String> {
    env::current_exe()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .map_err(|error| format!("Slate cannot find itself: {error}"))
}

fn listed(folder_of_slate: &Path) -> Result<Value, String> {
    let settings = Settings::read(folder_of_slate).map_err(|error| error.to_string())?;
    let exe = this_exe()?;
    let agents = AGENTS
        .iter()
        .map(|(id, name, about)| {
            let known = settings.agents.get(*id).cloned().unwrap_or_default();
            let base = folder(id);
            let native = base.as_ref().map(|base| base.join(file(id)));
            let adds = native
                .is_some()
                .then(|| added(id, "", &exe, known.seconds, false))
                .transpose()?;
            let files = if known.files.is_empty() {
                native
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect()
            } else {
                known.files.clone()
            };
            Ok(json!({
                "id": id,
                "name": name,
                "about": about,
                "on": known.on,
                "beacon": beacon_answers(id),
                "found": base.is_none_or(|base| base.is_dir()),
                "files": files,
                "adds": adds,
                "seconds": known.seconds,
                "away": known.away,
                "reply": known.reply,
                "wsl": known.wsl,
                "canReply": *id == "claude",
                "canWsl": matches!(*id, "claude" | "cursor"),
            }))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(json!({"agents": agents, "remembered": settings.remembered}))
}

pub fn act(folder_of_slate: &Path, body: &Value) -> Result<Value, String> {
    let request = body["do"].as_str().unwrap_or_default();
    if request == "approvals.list" {
        return listed(folder_of_slate);
    }
    let mut settings = Settings::read(folder_of_slate).map_err(|error| error.to_string())?;
    let save = |settings: &Settings| {
        settings
            .write(folder_of_slate)
            .map_err(|error| format!("The settings were not saved: {error}"))
    };
    if request == "approvals.forget" {
        settings.remembered.clear();
        save(&settings)?;
        return Ok("Nothing is allowed without asking any more".into());
    }
    let (id, name, _) = AGENTS
        .iter()
        .find(|(id, ..)| body["agent"] == *id)
        .ok_or("Unknown agent")?;
    let mut agent = settings.agents.remove(*id).unwrap_or_default();
    match request {
        "approvals.on" | "approvals.off" => agent.on = request == "approvals.on",
        "approvals.save" => {
            agent.seconds = body["seconds"]
                .as_u64()
                .unwrap_or(agent.seconds)
                .clamp(10, 3_600);
            agent.away = body["away"].as_bool().unwrap_or(agent.away);
            agent.reply = body["reply"].as_bool().unwrap_or(agent.reply);
            agent.wsl = body["wsl"].as_bool().unwrap_or(agent.wsl);
        }
        _ => return Err(format!("unknown request {request}")),
    }
    if request == "approvals.on" && beacon_answers(id) {
        return Err(format!(
            "Beacon already answers {name}, so Slate leaves it to Beacon"
        ));
    }
    let mut changed = Vec::new();
    if let Some(base) = folder(id) {
        if request == "approvals.on" && !base.is_dir() {
            return Err(format!(
                "{name} is not on this PC: {} is missing",
                base.display()
            ));
        }
        for path in &agent.files {
            let path = Path::new(path);
            take_if_reached(id, path)?;
            changed.push(path.display().to_string());
        }
        agent.files.clear();
        if agent.on {
            let exe = this_exe()?;
            put(id, &base.join(file(id)), &exe, agent.seconds)?;
            agent.files.push(base.join(file(id)).display().to_string());
            if agent.wsl {
                for distro in distro_folders(id) {
                    let path = distro.join(file(id));
                    put(id, &path, &from_linux(&exe), agent.seconds)?;
                    agent.files.push(path.display().to_string());
                }
            }
            changed.clone_from(&agent.files);
        }
    }
    let on = agent.on;
    settings.agents.insert((*id).to_owned(), agent);
    save(&settings)?;
    let what = match request {
        "approvals.save" => format!("Saved for {name}"),
        _ if on => format!("{name} now asks on the device. Start a new session"),
        _ => format!("{name} no longer asks on the device"),
    };
    Ok(if changed.is_empty() {
        what
    } else {
        format!("{what}. Changed {}", changed.join(", "))
    }
    .into())
}
