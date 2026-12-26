use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const NO_WINDOW: u32 = 0x0800_0000;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

pub fn until(patience: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + patience;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let draft = path.with_extension("slate-draft");
    let mut file = fs::File::create(&draft)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(draft, path)
}

pub fn ago(millis: u64) -> String {
    match millis / 60_000 {
        0 => "now".to_owned(),
        minutes @ 1..60 => format!("{minutes} min ago"),
        minutes @ 60..1_440 => format!("{} h ago", minutes / 60),
        minutes => format!("{} d ago", minutes / 1_440),
    }
}

pub fn span(millis: u64) -> String {
    match millis / 60_000 {
        minutes @ 0..60 => format!("{minutes} min"),
        minutes @ 60..1_440 => format!("{} h {} min", minutes / 60, minutes % 60),
        minutes => format!("{} d {} h", minutes / 1_440, minutes % 1_440 / 60),
    }
}

pub fn agent_name(key: &str) -> &str {
    match key {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "antigravity" => "Antigravity",
        "grok" => "Grok",
        "cursor" => "Cursor",
        "opencode" => "OpenCode",
        "copilot" => "Copilot",
        "pi" => "Pi",
        "gentle" => "Gentle Shell",
        "workbuddy" => "WorkBuddy",
        "vibe" => "Vibe",
        "zcode" => "Zcode",
        "minimax" => "MiniMax Code",
        "commandcode" => "Command Code",
        "hermes" => "Hermes",
        "cline" => "Cline",
        _ => "Agent",
    }
}
