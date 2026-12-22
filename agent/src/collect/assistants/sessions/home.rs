use super::files;
use crate::actions::CREATE_NO_WINDOW;
use crate::wait::until;
use std::fs;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, FILETIME};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

const RELIST: Duration = Duration::from_secs(30);
const STILL_ACTIVE: u32 = 259;
const MOST: usize = 8;

#[derive(Clone, Default)]
pub struct Home {
    pub path: PathBuf,
    pub local: PathBuf,
    pub roaming: PathBuf,
    pub distro: Option<String>,
    pub claude: Vec<PathBuf>,
    pub root: PathBuf,
}

impl Home {
    pub fn native(claude: Vec<&str>) -> Self {
        let folder = |key: &str| std::env::var_os(key).map(PathBuf::from).unwrap_or_default();
        Self {
            path: folder("USERPROFILE"),
            local: folder("LOCALAPPDATA"),
            roaming: folder("APPDATA"),
            claude: claude.into_iter().map(PathBuf::from).collect(),
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub fn made_up(path: &std::path::Path) -> Self {
        Self {
            path: path.to_owned(),
            local: path.join("local"),
            roaming: path.join("roaming"),
            distro: Some("made-up".to_owned()),
            ..Self::default()
        }
    }

    pub fn env(&self, key: &str) -> Option<PathBuf> {
        std::env::var_os(key)
            .filter(|value| !value.is_empty() && self.distro.is_none())
            .map(PathBuf::from)
    }

    pub fn or(&self, key: &str, folder: &str) -> PathBuf {
        self.env(key).unwrap_or_else(|| self.path.join(folder))
    }

    pub fn alive(&self, pid: u64, start: Option<u64>) -> bool {
        match self.distro {
            None => running(pid as u32, start),
            Some(_) => fs::read_to_string(self.root.join(format!(r"proc\{pid}\stat")))
                .is_ok_and(|stat| start.is_none() || linux_start(&stat) == start),
        }
    }
}

fn linux_start(stat: &str) -> Option<u64> {
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()
}

fn running(pid: u32, start: Option<u64>) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let process = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(process) => process,
            Err(error) => return error.code() == ERROR_ACCESS_DENIED.to_hresult(),
        };
        let mut code = 0;
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        let alive = GetExitCodeProcess(process, &mut code).is_ok() && code == STILL_ACTIVE;
        let same = start.is_none_or(|start| {
            GetProcessTimes(process, created, exited, kernel, user).is_err()
                || (u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
                    .abs_diff(start)
                    < 10_000_000
        });
        let _ = CloseHandle(process);
        alive && same
    }
}

#[derive(Default)]
pub struct Distros {
    known: Option<(Instant, Vec<Home>)>,
}

impl Distros {
    pub fn homes(&mut self) -> Vec<Home> {
        match &self.known {
            Some((at, homes)) if at.elapsed() < RELIST => homes.clone(),
            _ => {
                let homes = running_distros()
                    .into_iter()
                    .take(MOST)
                    .flat_map(|distro| {
                        homes_in(PathBuf::from(format!(r"\\wsl.localhost\{distro}")), &distro)
                    })
                    .collect::<Vec<_>>();
                self.known = Some((Instant::now(), homes.clone()));
                homes
            }
        }
    }
}

fn homes_in(root: PathBuf, distro: &str) -> Vec<Home> {
    let mut users = files::entries(&root.join("home"));
    users.push(root.join("root"));
    users
        .into_iter()
        .filter(|path| path.is_dir())
        .map(|path| Home {
            local: path.join(r".local\share"),
            roaming: path.join(".config"),
            path,
            distro: Some(distro.to_owned()),
            claude: Vec::new(),
            root: root.clone(),
        })
        .collect()
}

fn running_distros() -> Vec<String> {
    let Ok(mut child) = Command::new("wsl.exe")
        .args(["--list", "--running", "--quiet"])
        .env("WSL_UTF8", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    else {
        return Vec::new();
    };
    if !until(Duration::from_secs(5), || {
        child.try_wait().is_ok_and(|status| status.is_some())
    }) {
        let _ = child.kill();
        return Vec::new();
    }
    let mut output = String::new();
    let read = child
        .stdout
        .take()
        .map(|mut stdout| stdout.read_to_string(&mut output));
    match read {
        Some(Ok(_)) if child.wait().is_ok_and(|status| status.success()) => distro_names(&output),
        _ => Vec::new(),
    }
}

fn distro_names(output: &str) -> Vec<String> {
    output
        .replace('\0', "")
        .lines()
        .map(|line| line.trim_start_matches('\u{feff}').trim())
        .filter(|line| !line.is_empty() && !line.contains(':'))
        .filter(|line| !line.starts_with("docker-desktop"))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_distros_and_process_starts_are_read() {
        assert_eq!(distro_names("Ubuntu\r\ndocker-desktop\r\n\r\n"), ["Ubuntu"]);
        let stat = format!("7 (a b) c) S {} 4242 0", "0 ".repeat(18).trim_end());
        assert_eq!(linux_start(&stat), Some(4242));
        assert!(running(std::process::id(), None));
        assert!(!running(std::process::id(), Some(1)));
    }
}
