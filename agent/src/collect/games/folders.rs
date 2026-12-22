use super::stores::registry_text;
use super::{Game, Start, folder, plain};
use crate::collect::startup;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_QWORD};

const CHILDREN: &str = r"System\GameConfigStore\Children";
const DEPTH: usize = 4;
const HELPERS: [&str; 19] = [
    "unins",
    "setup",
    "install",
    "redist",
    "vcredist",
    "vc_red",
    "dxweb",
    "crashpad",
    "crashhandler",
    "crashreport",
    "helper",
    "quicksfv",
    "x360ce",
    "config",
    "updat",
    "dotnet",
    "cleanup",
    "activat",
    "touchup",
];
const ASIDE: [&str; 9] = [
    "_redist",
    "redist",
    "redistributables",
    "_commonredist",
    "commonredist",
    "__installer",
    "directx",
    "support",
    "engine",
];
const INNER: [&str; 7] = ["bin", "x64", "x86", "win64", "win32", "game", "x64_dx12"];
const STORES: [&str; 3] = [r"\steamapps\", r"\windowsapps\", r"\xboxgames\"];

pub struct Ran {
    pub program: PathBuf,
    pub played: u64,
    pub game: bool,
}

pub fn helper(file: &str) -> bool {
    let file = file.to_ascii_lowercase();
    HELPERS.iter().any(|word| file.contains(word))
}

pub fn pick(name: &str, programs: &[(PathBuf, u64)]) -> Option<PathBuf> {
    let wanted = plain(name);
    programs
        .iter()
        .filter(|(path, _)| {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let aside = path.parent().is_some_and(|parent| {
                parent.iter().any(|part| {
                    ASIDE.contains(&part.to_string_lossy().to_ascii_lowercase().as_str())
                })
            });
            !helper(&file) && !aside
        })
        .min_by_key(|(path, size)| {
            let stem = plain(&path.file_stem().unwrap_or_default().to_string_lossy());
            let depth = path.iter().count();
            (
                depth > 1,
                !stem.ends_with("shipping"),
                stem.contains("launcher"),
                stem.is_empty() || !(wanted.contains(&stem) || stem.contains(&wanted)),
                depth,
                u64::MAX - size,
            )
        })
        .map(|(path, _)| path.clone())
}

fn programs(root: &Path, under: &Path, found: &mut Vec<(PathBuf, u64)>) {
    for entry in fs::read_dir(root.join(under))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = under.join(entry.file_name());
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if path.iter().count() < DEPTH {
                programs(root, &path, found);
            }
        } else if path
            .extension()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("exe"))
        {
            found.push((path, entry.metadata().map_or(0, |file| file.len())));
        }
    }
}

pub fn program(location: &Path) -> Option<PathBuf> {
    let mut found = Vec::new();
    programs(location, Path::new(""), &mut found);
    let name = location.file_name()?.to_string_lossy();
    pick(&name, &found).map(|path| location.join(path))
}

pub fn title(folder: &str) -> String {
    let mut depth = 0;
    let bare = folder
        .chars()
        .filter(|letter| match letter {
            '[' => {
                depth += 1;
                false
            }
            ']' => {
                depth -= 1;
                false
            }
            _ => depth == 0,
        })
        .collect::<String>();
    bare.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn other(location: &Path, program: PathBuf) -> Game {
    Game {
        id: format!("other:{}", program.display()),
        name: title(&location.file_name().unwrap_or_default().to_string_lossy()),
        ready: true,
        folders: vec![folder(location)],
        start: Start::Run(program.clone(), String::new()),
        icon: program.display().to_string(),
        proof: program,
        ..Game::default()
    }
}

pub fn named(folders: &[&str], taken: &[String]) -> Vec<Game> {
    folders
        .iter()
        .map(|line| Path::new(line.trim_matches('"')))
        .flat_map(|root| {
            let loose = fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .any(|file| {
                    let name = file.file_name().to_string_lossy().to_ascii_lowercase();
                    name.ends_with(".exe") && !helper(&name)
                });
            if loose {
                return vec![root.to_path_buf()];
            }
            fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect()
        })
        .filter(|location| {
            let location = folder(location);
            !taken.iter().any(|known| known.starts_with(&location))
        })
        .filter_map(|location| Some(other(&location, program(&location)?)))
        .collect()
}

pub fn home(program: &Path) -> Option<&Path> {
    let mut location = program.parent()?;
    if let Some(binaries) = location.ancestors().find(|part| {
        part.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("Binaries"))
    }) {
        return binaries.parent()?.parent();
    }
    while location
        .file_name()
        .is_some_and(|name| INNER.contains(&name.to_string_lossy().to_ascii_lowercase().as_str()))
    {
        location = location.parent()?;
    }
    Some(location)
}

pub fn ran() -> Vec<Ran> {
    startup::keys(HKEY_CURRENT_USER, CHILDREN)
        .iter()
        .filter_map(|child| {
            let key = format!(r"{CHILDREN}\{child}");
            let program = registry_text(HKEY_CURRENT_USER, &key, "MatchedExeFullPath")?;
            let played =
                startup::registry(HKEY_CURRENT_USER, &key, "LastAccessed", RRF_RT_REG_QWORD)
                    .and_then(|bytes| Some(u64::from_le_bytes(bytes.try_into().ok()?)))
                    .map_or(0, unix);
            Some(Ran {
                program: program.into(),
                played,
                game: registry_text(HKEY_CURRENT_USER, &key, "TitleId").is_some(),
            })
        })
        .collect()
}

pub fn unix(filetime: u64) -> u64 {
    (filetime / 10_000_000).saturating_sub(11_644_473_600)
}

pub fn recognised(ran: &[Ran]) -> Vec<Game> {
    ran.iter()
        .filter(|ran| {
            let path = ran.program.to_string_lossy().to_ascii_lowercase();
            ran.game && !STORES.iter().any(|store| path.contains(store))
        })
        .filter_map(|ran| {
            let file = ran.program.file_name()?.to_string_lossy();
            home(&ran.program)
                .filter(|_| !helper(&file))
                .map(|location| other(location, ran.program.clone()))
        })
        .collect()
}
