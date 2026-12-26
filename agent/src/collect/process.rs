use super::processes::{Running, is_protected, snapshot};
use crate::wait::until;
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass,
    GetProcessInformation, GetProcessTimes, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS,
    NORMAL_PRIORITY_CLASS, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_CREATION_FLAGS,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, ProcessPowerThrottling, SetPriorityClass,
    SetProcessInformation, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

const SHELL: &str = "explorer.exe";
const HOSTS: [&str; 8] = [
    "node.exe",
    "python.exe",
    "pythonw.exe",
    "pwsh.exe",
    "powershell.exe",
    "cmd.exe",
    "java.exe",
    "javaw.exe",
];
const LEVELS: [(&str, &str, PROCESS_CREATION_FLAGS); 5] = [
    ("idle", "low", IDLE_PRIORITY_CLASS),
    ("below", "below normal", BELOW_NORMAL_PRIORITY_CLASS),
    ("normal", "normal", NORMAL_PRIORITY_CLASS),
    ("above", "above normal", ABOVE_NORMAL_PRIORITY_CLASS),
    ("high", "high", HIGH_PRIORITY_CLASS),
];

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn open(process: &Running, rights: PROCESS_ACCESS_RIGHTS) -> Option<Handle> {
    unsafe {
        let handle = Handle(
            OpenProcess(
                rights | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                process.id,
            )
            .ok()?,
        );
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        GetProcessTimes(handle.0, created, exited, kernel, user).ok()?;
        (super::stats::ticks(*created) as i64 == process.born).then_some(handle)
    }
}

fn root<'a>(all: &'a [Running], mut chosen: &'a Running) -> &'a Running {
    while let Some(parent) = all.iter().find(|parent| {
        parent.id == chosen.parent && parent.born <= chosen.born && parent.name == chosen.name
    }) {
        if parent.id == chosen.id {
            break;
        }
        chosen = parent;
    }
    chosen
}

fn tree<'a>(all: &'a [Running], top: &'a Running, spare: u32) -> Vec<&'a Running> {
    let mut found = vec![top];
    let mut next = 0;
    while next < found.len() {
        let parent = found[next];
        for child in all {
            if child.parent == parent.id
                && child.born >= parent.born
                && child.id != spare
                && !is_protected(&child.name)
                && !found.iter().any(|known| known.id == child.id)
            {
                found.push(child);
            }
        }
        next += 1;
    }
    found
}

fn instance<'a>(all: &'a [Running], top: &'a Running) -> Vec<&'a Running> {
    let mut found = tree(all, top, std::process::id());
    found.retain(|process| process.name == top.name);
    found
}

fn end(processes: &[&Running]) -> usize {
    let ended = processes
        .iter()
        .filter_map(|process| {
            let handle = open(process, PROCESS_TERMINATE | PROCESS_SYNCHRONIZE)?;
            unsafe { TerminateProcess(handle.0, 1) }.ok()?;
            Some(handle)
        })
        .collect::<Vec<_>>();
    ended
        .iter()
        .filter(|handle| unsafe { WaitForSingleObject(handle.0, 3_000) } == WAIT_OBJECT_0)
        .count()
}

fn priority(process: &Running) -> Option<PROCESS_CREATION_FLAGS> {
    let handle = open(process, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let class = unsafe { GetPriorityClass(handle.0) };
    (class != 0).then_some(PROCESS_CREATION_FLAGS(class))
}

fn throttling(on: bool) -> PROCESS_POWER_THROTTLING_STATE {
    PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if on {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
    }
}

fn efficient(process: &Running) -> Option<bool> {
    let handle = open(process, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut state = throttling(false);
    unsafe {
        GetProcessInformation(
            handle.0,
            ProcessPowerThrottling,
            (&raw mut state).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    }
    .ok()?;
    Some(state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0)
}

fn set_priority(processes: &[&Running], class: PROCESS_CREATION_FLAGS) -> usize {
    processes
        .iter()
        .filter(|process| {
            open(process, PROCESS_SET_INFORMATION)
                .is_some_and(|handle| unsafe { SetPriorityClass(handle.0, class) }.is_ok())
                && priority(process) == Some(class)
        })
        .count()
}

fn set_efficient(processes: &[&Running], on: bool) -> usize {
    processes
        .iter()
        .filter(|process| {
            let mut state = throttling(on);
            if !on {
                state.ControlMask = 0;
            }
            open(process, PROCESS_SET_INFORMATION).is_some_and(|handle| unsafe {
                SetProcessInformation(
                    handle.0,
                    ProcessPowerThrottling,
                    (&raw const state).cast(),
                    size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
                )
                .is_ok()
                    && (!on && priority(process) != Some(IDLE_PRIORITY_CLASS)
                        || SetPriorityClass(
                            handle.0,
                            if on {
                                IDLE_PRIORITY_CLASS
                            } else {
                                NORMAL_PRIORITY_CLASS
                            },
                        )
                        .is_ok())
            }) && efficient(process).is_none_or(|now| now == on)
        })
        .count()
}

fn count(done: usize, all: usize) -> String {
    match (done, all) {
        (1, 1) => String::new(),
        (done, all) if done == all => format!(" ({all} processes)"),
        _ => format!(" ({done} of {all} processes)"),
    }
}

fn path(process: &Running) -> Option<String> {
    super::audio::process_path(process.id)
}

pub fn show_in_explorer(argument: &str, what: &str) -> Result<String, String> {
    let front = || unsafe { GetForegroundWindow() };
    let before = front();
    std::process::Command::new(SHELL)
        .raw_arg(argument)
        .spawn()
        .map_err(|error| format!("Explorer did not start: {error}"))?;
    Ok(
        if until(Duration::from_secs(4), || {
            !front().is_invalid() && front() != before
        }) {
            format!("{what} is open in Explorer on the PC")
        } else {
            format!("Explorer was asked to show {what}")
        },
    )
}

fn restart(all: &[Running], group: &[&Running], top: &Running) -> Result<String, String> {
    let name = top.name.as_str();
    if HOSTS.iter().any(|host| name.eq_ignore_ascii_case(host)) {
        return Err(format!("{name} runs scripts. Restart it on the PC"));
    }
    let path = path(top).ok_or_else(|| format!("Windows does not say where {name} is"))?;
    if path.contains(r"\WindowsApps\") {
        return Err(format!("{name} is a Store app. Restart it on the PC"));
    }
    let newest = all.iter().map(|process| process.born).max().unwrap_or(0);
    let closing = if name.eq_ignore_ascii_case(SHELL) {
        group.to_vec()
    } else {
        instance(all, top)
    };
    if end(&closing) == 0 {
        return Err(format!("{name} can't be ended"));
    }
    let back = || {
        snapshot()
            .iter()
            .any(|process| process.born > newest && process.name.eq_ignore_ascii_case(name))
    };
    if !(name.eq_ignore_ascii_case(SHELL) && until(Duration::from_secs(5), back)) {
        let mut command = std::process::Command::new(&path);
        if let Some(folder) = Path::new(&path).parent() {
            command.current_dir(folder);
        }
        command
            .spawn()
            .map_err(|error| format!("{name} closed but did not start again: {error}"))?;
    }
    std::thread::sleep(Duration::from_secs(1));
    if until(Duration::from_secs(4), back) {
        Ok(format!("{name} restarted"))
    } else {
        Err(format!("{name} closed but is not running again"))
    }
}

fn refusal(act: &str, name: &str) -> Option<String> {
    if is_protected(name) {
        Some(format!("Windows needs {name}"))
    } else if matches!(act, "process.end" | "process.tree") && name.eq_ignore_ascii_case(SHELL) {
        Some("Everything on the desktop runs under Explorer. Restart it instead".to_owned())
    } else {
        None
    }
}

pub fn act(message: &Value) -> Result<Value, String> {
    let name = message["name"].as_str().ok_or("a process is needed")?;
    let act = message["act"].as_str().unwrap_or_default();
    let all = snapshot();
    let chosen = match message["pid"].as_u64() {
        Some(id) => {
            let born: i64 = message["born"]
                .as_str()
                .and_then(|born| born.parse().ok())
                .ok_or("a process is needed")?;
            all.iter().find(|process| {
                u64::from(process.id) == id && process.born == born && process.name == name
            })
        }
        None if act == "process.restart" => all.iter().find(|process| process.name == name),
        None => return Err("a process is needed".to_owned()),
    }
    .ok_or_else(|| format!("{name} already closed"))?;
    let top = root(&all, chosen);
    let group = all
        .iter()
        .filter(|process| process.name == name)
        .collect::<Vec<_>>();
    if act == "process.info" {
        let path = path(top);
        return Ok(json!({
            "title": path.as_deref().map(crate::apps::title),
            "path": path,
            "priority": priority(top).and_then(|class| LEVELS.iter().find(|level| level.2 == class)).map(|level| level.0),
            "efficiency": efficient(top),
            "started": top.born / 10_000_000 - 11_644_473_600,
            "parent": all.iter().find(|parent| parent.id == top.parent && parent.born <= top.born).map(|parent| parent.name.as_str()),
            "count": group.len(),
            "threads": group.iter().map(|process| u64::from(process.threads)).sum::<u64>(),
            "handles": group.iter().map(|process| u64::from(process.handles)).sum::<u64>(),
        }));
    }
    if act == "process.show" {
        let path = path(top).ok_or_else(|| format!("Windows does not say where {name} is"))?;
        return show_in_explorer(&format!("/select,\"{path}\""), name).map(Value::from);
    }
    if let Some(why) = refusal(act, name) {
        return Err(why);
    }
    match act {
        "process.priority" => {
            let (_, label, class) = LEVELS
                .iter()
                .find(|level| message["level"] == level.0)
                .ok_or("a priority is needed")?;
            match set_priority(&group, *class) {
                0 => Err(format!("Windows did not change {name}")),
                done => Ok(format!(
                    "{name} runs at {label} priority{}",
                    count(done, group.len())
                )),
            }
        }
        "process.efficiency" => {
            let on = message["on"].as_bool().ok_or("on or off is needed")?;
            match set_efficient(&group, on) {
                0 => Err(format!("Windows did not change {name}")),
                done => Ok(format!(
                    "Efficiency mode is {} for {name}{}",
                    if on { "on" } else { "off" },
                    count(done, group.len())
                )),
            }
        }
        "process.tree" => {
            let tree = tree(&all, top, std::process::id());
            match end(&tree) {
                0 => Err(format!("{name} can't be ended")),
                done => Ok(format!(
                    "{name} and what it started are closed{}",
                    count(done, tree.len())
                )),
            }
        }
        "process.restart" => restart(&all, &group, top),
        "process.end" => {
            end(&group);
            let still = snapshot();
            match group
                .iter()
                .filter(|one| {
                    !still
                        .iter()
                        .any(|now| now.id == one.id && now.born == one.born)
                })
                .count()
            {
                0 => Err(format!("{name} can't be ended")),
                done => Ok(format!("{name} is closed{}", count(done, group.len()))),
            }
        }
        other => Err(format!("unknown process action {other}")),
    }
    .map(Value::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(id: u32, parent: u32, born: i64, name: &str) -> Running {
        Running {
            id,
            parent,
            born,
            name: name.to_owned(),
            threads: 1,
            handles: 1,
        }
    }

    #[test]
    fn a_tree_starts_at_the_oldest_of_the_same_name_and_skips_reused_ids() {
        let all = [
            running(1, 0, 10, "shell.exe"),
            running(2, 1, 20, "app.exe"),
            running(3, 2, 30, "app.exe"),
            running(4, 3, 40, "helper.exe"),
            running(5, 2, 5, "older.exe"),
            running(6, 2, 50, "slate-self.exe"),
        ];
        assert_eq!(root(&all, &all[2]).id, 2);
        let found = tree(&all, &all[1], 6);
        assert_eq!(
            found.iter().map(|process| process.id).collect::<Vec<_>>(),
            [2, 3, 4]
        );
    }

    #[test]
    fn ending_a_process_ends_every_one_of_its_name() {
        let name = format!("slate-end-{}.exe", std::process::id());
        let copy = std::env::temp_dir().join(&name);
        std::fs::copy(r"C:\Windows\System32\PING.EXE", &copy).unwrap();
        let mut children = [(); 2].map(|_| {
            std::process::Command::new(&copy)
                .args(["-n", "30", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        });
        let all = snapshot();
        let born = all
            .iter()
            .find(|process| process.id == children[0].id())
            .unwrap()
            .born;
        let ask = |born: i64| {
            act(&json!({
                "act": "process.end",
                "pid": children[0].id(),
                "born": born.to_string(),
                "name": name,
            }))
        };
        assert!(ask(1).unwrap_err().contains("already closed"));
        let said = ask(born).unwrap();
        assert_eq!(said, format!("{name} is closed (2 processes)"));
        for child in &mut children {
            child.wait().unwrap();
        }
        std::fs::remove_file(copy).unwrap();
    }

    #[test]
    fn windows_own_processes_are_not_ended() {
        let system = snapshot()
            .into_iter()
            .find(|process| process.name == "System")
            .unwrap();
        let refused = act(&json!({
            "act": "process.end",
            "pid": system.id,
            "born": system.born.to_string(),
            "name": system.name,
        }));
        assert_eq!(refused.unwrap_err(), "Windows needs System");
    }

    #[test]
    fn the_desktop_is_restarted_and_never_just_ended() {
        for act in ["process.end", "process.tree"] {
            assert!(refusal(act, "Explorer.exe").is_some());
        }
        assert_eq!(refusal("process.restart", "explorer.exe"), None);
        assert_eq!(refusal("process.end", "app.exe"), None);
    }

    #[test]
    fn a_restart_closes_one_copy_of_a_program_and_leaves_the_others() {
        let all = [
            running(1, 0, 10, "app.exe"),
            running(2, 1, 20, "app.exe"),
            running(3, 1, 30, "helper.exe"),
            running(4, 0, 40, "app.exe"),
        ];
        let found = instance(&all, &all[0]);
        assert_eq!(
            found.iter().map(|process| process.id).collect::<Vec<_>>(),
            [1, 2]
        );
    }

    #[test]
    fn efficiency_off_leaves_a_priority_it_did_not_set() {
        let mut child = std::process::Command::new("ping.exe")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let all = snapshot();
        let own = all.iter().find(|process| process.id == child.id()).unwrap();
        assert_eq!(set_priority(&[own], BELOW_NORMAL_PRIORITY_CLASS), 1);
        assert_eq!(set_efficient(&[own], false), 1);
        assert_eq!(priority(own), Some(BELOW_NORMAL_PRIORITY_CLASS));
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn priority_and_efficiency_change_on_a_process_of_our_own() {
        let mut child = std::process::Command::new("ping.exe")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let all = snapshot();
        let own = all.iter().find(|process| process.id == child.id()).unwrap();
        assert_eq!(set_priority(&[own], BELOW_NORMAL_PRIORITY_CLASS), 1);
        assert_eq!(set_efficient(&[own], true), 1);
        assert_eq!(efficient(own), Some(true));
        assert_eq!(end(&tree(&all, own, 0)), 1);
        child.wait().unwrap();
    }
}
