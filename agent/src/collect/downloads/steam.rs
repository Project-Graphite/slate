use super::{Found, Open, Source, Stage, millis};
use crate::collect::audio::process_path;
use crate::collect::games::{STEAM, STEAM_TOOLS, pairs, registry_text};
use crate::collect::startup;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::SystemInformation::GetLocalTime;

const INSTALLED: u64 = 4;
const STARTED: u64 = 1024;
const PAUSED: u64 = 2;
const NOT_FAILED: [u64; 3] = [0, 3, 4];
const DISK_FULL: u64 = 12;
const TAIL: u64 = 64 * 1024;
const RATE_LASTS: u32 = 150;
const DAY: u32 = 24 * 60 * 60;
const CHANGED: &str = " App update changed : ";

#[derive(Clone, Debug, Default, PartialEq)]
struct Manifest {
    app: String,
    name: String,
    flags: u64,
    result: u64,
    have: u64,
    full: u64,
    staged: u64,
    to_stage: u64,
}

#[derive(Default)]
pub struct Steam {
    kept: HashMap<PathBuf, (SystemTime, Manifest)>,
}

impl Steam {
    pub fn read(&mut self) -> Vec<Found> {
        let Some(steam) = registry_text(HKEY_CURRENT_USER, STEAM, "SteamPath") else {
            return Vec::new();
        };
        let now = unsafe { GetLocalTime() };
        self.look(
            Path::new(&steam),
            is_open(),
            u32::from(now.wHour) * 3_600 + u32::from(now.wMinute) * 60 + u32::from(now.wSecond),
            |app| dword(&format!(r"{STEAM}\Apps\{app}"), "Updating") == Some(1),
        )
    }

    fn look(
        &mut self,
        steam: &Path,
        open: bool,
        clock: u32,
        updating: impl Fn(&str) -> bool,
    ) -> Vec<Found> {
        self.refresh(steam);
        let started = self
            .kept
            .values()
            .filter(|(_, manifest)| manifest.flags & STARTED != 0)
            .collect::<Vec<_>>();
        if started.is_empty() {
            return Vec::new();
        }
        let log = if open {
            tail(&steam.join(r"logs\content_log.txt")).unwrap_or_default()
        } else {
            String::new()
        };
        let doing = started
            .iter()
            .map(|(_, manifest)| {
                let steps = steps(&log, &manifest.app);
                (open && steps.map_or_else(|| updating(&manifest.app), runs)).then(|| {
                    steps.map_or_else(
                        || {
                            if manifest.have < manifest.full {
                                Stage::Downloading
                            } else {
                                Stage::Installing
                            }
                        },
                        stage,
                    )
                })
            })
            .collect::<Vec<_>>();
        let busy = doing.iter().any(Option::is_some);
        let rate = rate(&log, clock);
        started
            .iter()
            .zip(doing)
            .map(|((at, manifest), doing)| {
                let stage = doing.unwrap_or(match manifest.result {
                    PAUSED => Stage::Paused,
                    result if !NOT_FAILED.contains(&result) => Stage::Failed,
                    _ if busy => Stage::Waiting,
                    _ => Stage::Paused,
                });
                let (have, full) = match stage {
                    Stage::Preparing | Stage::Verifying => (0, 0),
                    Stage::Installing => (manifest.staged, manifest.to_stage),
                    _ if manifest.have >= manifest.full => (manifest.staged, manifest.to_stage),
                    _ => (manifest.have, manifest.full),
                };
                Found {
                    id: format!("steam:{}", manifest.app),
                    name: manifest.name.clone(),
                    from: "Steam".to_owned(),
                    source: Source::Steam,
                    stage,
                    have,
                    full,
                    at: millis(*at),
                    rate: rate.filter(|_| stage == Stage::Downloading),
                    why: if stage == Stage::Failed && manifest.result == DISK_FULL {
                        "The disk is full"
                    } else {
                        ""
                    },
                    open: Open::Nothing,
                }
            })
            .collect()
    }

    pub fn ended(&self, found: &Found) -> Option<Found> {
        let app = found.id.strip_prefix("steam:")?;
        self.kept
            .values()
            .find(|(_, manifest)| {
                manifest.app == app && manifest.flags & (INSTALLED | STARTED) == INSTALLED
            })
            .map(|_| Found {
                stage: Stage::Done,
                open: if STEAM_TOOLS.contains(&app) {
                    Open::Nothing
                } else {
                    Open::Game
                },
                ..found.clone()
            })
    }

    fn refresh(&mut self, steam: &Path) {
        let libraries =
            fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf")).unwrap_or_default();
        let mut before = std::mem::take(&mut self.kept);
        self.kept = pairs(&libraries)
            .filter(|(key, _)| *key == "path")
            .flat_map(|(_, library)| fs::read_dir(Path::new(&library).join("steamapps")))
            .flatten()
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "acf"))
            .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?.modified().ok()?)))
            .filter_map(|(path, at)| {
                let known = before.remove(&path);
                let same = known.as_ref().is_some_and(|(seen, _)| *seen == at);
                let fresh = (!same)
                    .then(|| manifest(&fs::read_to_string(&path).ok()?))
                    .flatten()
                    .map(|manifest| (at, manifest));
                Some((path, fresh.or(known)?))
            })
            .collect();
    }
}

fn dword(key: &str, value: &str) -> Option<u32> {
    startup::registry(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD)
        .map(|bytes| startup::number(&bytes))
}

fn is_open() -> bool {
    dword(&format!(r"{STEAM}\ActiveProcess"), "pid")
        .and_then(process_path)
        .is_some_and(|path| path.to_lowercase().ends_with(r"\steam.exe"))
}

fn manifest(text: &str) -> Option<Manifest> {
    if !text.trim_end().ends_with('}') {
        return None;
    }
    let value = |wanted: &str| {
        pairs(text)
            .find(|(key, _)| key.eq_ignore_ascii_case(wanted))
            .map(|(_, value)| value)
    };
    let number = |key: &str| {
        value(key)
            .and_then(|value| value.parse().ok())
            .unwrap_or_default()
    };
    Some(Manifest {
        app: value("appid")?,
        name: value("name")?,
        flags: number("StateFlags"),
        result: number("UpdateResult"),
        have: number("BytesDownloaded"),
        full: number("BytesToDownload"),
        staged: number("BytesStaged"),
        to_stage: number("BytesToStage"),
    })
}

fn tail(log: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(log)?;
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn steps<'a>(log: &'a str, app: &str) -> Option<&'a str> {
    let mark = format!("AppID {app}{CHANGED}");
    log.lines()
        .rev()
        .find_map(|line| Some(line.split_once(&mark)?.1))
}

fn runs(steps: &str) -> bool {
    steps.contains("Running Update")
}

fn stage(steps: &str) -> Stage {
    let doing = |word: &str| steps.contains(word);
    if doing("Downloading") {
        Stage::Downloading
    } else if doing("Verifying") {
        Stage::Verifying
    } else if doing("Staging") || doing("Committing") {
        Stage::Installing
    } else {
        Stage::Preparing
    }
}

fn rate(log: &str, clock: u32) -> Option<u64> {
    let line = log
        .lines()
        .rev()
        .take_while(|line| !line.contains(CHANGED))
        .find(|line| line.contains("Current download rate: "))?;
    let (time, rate) = line.split_once("] Current download rate: ")?;
    let at = time
        .rsplit(' ')
        .next()?
        .split(':')
        .try_fold(0, |sum, part| Some(sum * 60 + part.parse::<u32>().ok()?))?;
    let megabits = rate.strip_suffix(" Mbps")?.parse::<f64>().ok()?;
    ((clock + DAY).saturating_sub(at) % DAY < RATE_LASTS && megabits > 0.)
        .then_some((megabits * 125_000.) as u64)
}

#[cfg(test)]
mod tests {
    use super::super::tests::Folder;
    use super::*;

    const LOG: &str = "[2026-12-25 04:06:01] AppID 70 state changed : Update Required,Update Queued,Update Started,\n\
        [2026-12-25 04:06:02] AppID 70 App update changed : Running Update,Reconfiguring,\n\
        [2026-12-25 04:06:03] AppID 70 App update changed : Running Update,Downloading,Staging,\n\
        [2026-12-25 04:07:03] Current download rate: 80.0 Mbps\n\
        [2026-12-25 04:07:09] Failed to write app state file\n";

    fn steam(name: &str, games: &[(&str, &str)], log: &str) -> Folder {
        let folder = Folder::new(name);
        let library = folder.0.display().to_string().replace('\\', r"\\");
        folder.write(
            r"steamapps\libraryfolders.vdf",
            &format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{library}\"\n\t}}\n}}"
            ),
        );
        for (app, fields) in games {
            keep(&folder, app, fields);
        }
        folder.write(r"logs\content_log.txt", log);
        folder
    }

    fn keep(folder: &Folder, app: &str, fields: &str) {
        let fields = fields
            .split(' ')
            .filter_map(|field| field.split_once('='))
            .map(|(key, value)| format!("\t\"{key}\"\t\t\"{value}\"\n"))
            .collect::<String>();
        folder.write(
            &format!(r"steamapps\appmanifest_{app}.acf"),
            &format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{app}\"\n\t\"name\"\t\t\"Game {app}\"\n{fields}}}"),
        );
    }

    fn at(time: &str) -> u32 {
        time.split(':')
            .fold(0, |sum, part| sum * 60 + part.parse::<u32>().unwrap())
    }

    #[test]
    fn a_game_that_comes_in_has_its_bytes_and_steams_own_rate() {
        let folder = steam(
            "steam-in",
            &[
                (
                    "70",
                    "StateFlags=1026 UpdateResult=0 BytesToDownload=1000 BytesDownloaded=250",
                ),
                ("80", "StateFlags=4 BytesToDownload=9 BytesDownloaded=9"),
            ],
            LOG,
        );
        let found = Steam::default().look(&folder.0, true, at("04:08:00"), |_| false);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (
                found[0].id.as_str(),
                found[0].stage,
                found[0].have,
                found[0].full,
                found[0].rate
            ),
            ("steam:70", Stage::Downloading, 250, 1000, Some(10_000_000))
        );
        let later = Steam::default().look(&folder.0, true, at("04:20:00"), |_| false);
        assert_eq!(later[0].rate, None);
    }

    #[test]
    fn what_steam_does_is_read_from_its_log() {
        let game =
            "StateFlags=1026 BytesToDownload=9 BytesDownloaded=9 BytesToStage=40 BytesStaged=10";
        for (steps, wanted, have, full) in [
            ("Running Update,Preallocating,", Stage::Preparing, 0, 0),
            (
                "Running Update,Verifying Installed,",
                Stage::Verifying,
                0,
                0,
            ),
            ("Running Update,Staging,", Stage::Installing, 10, 40),
            ("Running Update,Committing,", Stage::Installing, 10, 40),
            ("None", Stage::Paused, 10, 40),
        ] {
            let folder = steam(
                "steam-steps",
                &[("70", game)],
                &format!("{LOG}[2026-12-25 04:09:00] AppID 70 App update changed : {steps}\n"),
            );
            let found = Steam::default().look(&folder.0, true, 0, |_| true);
            assert_eq!(
                (found[0].stage, found[0].have, found[0].full),
                (wanted, have, full),
                "{steps}"
            );
        }
    }

    #[test]
    fn without_a_line_in_the_log_the_registry_says_whether_it_runs() {
        let folder = steam(
            "steam-quiet",
            &[("70", "StateFlags=1026 BytesToDownload=9 BytesDownloaded=2")],
            "",
        );
        let stage =
            |open, updating| Steam::default().look(&folder.0, open, 0, move |_| updating)[0].stage;
        assert_eq!(stage(true, true), Stage::Downloading);
        assert_eq!(stage(true, false), Stage::Paused);
        assert_eq!(stage(false, true), Stage::Paused);
    }

    #[test]
    fn paused_waiting_and_failed_are_told_apart() {
        let unfinished = |result: u64| {
            format!("StateFlags=1026 UpdateResult={result} BytesToDownload=9 BytesDownloaded=2")
        };
        let (paused, suspended, full, broken) =
            (unfinished(2), unfinished(4), unfinished(12), unfinished(9));
        let folder = steam(
            "steam-apart",
            &[
                ("70", "StateFlags=1026 BytesToDownload=9 BytesDownloaded=2"),
                ("71", &paused),
                ("72", &suspended),
                ("73", &full),
                ("74", &broken),
            ],
            LOG,
        );
        let mut found = Steam::default().look(&folder.0, true, 0, |_| false);
        found.sort_by(|one, other| one.id.cmp(&other.id));
        assert_eq!(
            found
                .iter()
                .map(|one| (one.stage, one.why))
                .collect::<Vec<_>>(),
            [
                (Stage::Downloading, ""),
                (Stage::Paused, ""),
                (Stage::Waiting, ""),
                (Stage::Failed, "The disk is full"),
                (Stage::Failed, ""),
            ]
        );
    }

    #[test]
    fn a_game_is_done_only_when_steam_says_it_is_installed() {
        let running = "StateFlags=1026 BytesToDownload=9 BytesDownloaded=2";
        let folder = steam("steam-done", &[("70", running), ("228980", running)], LOG);
        let mut steam = Steam::default();
        let found = steam.look(&folder.0, true, 0, |_| false);
        assert_eq!(steam.ended(&found[0]), None);
        folder.write(
            r"steamapps\appmanifest_70.acf",
            "\"AppState\"\n{\n\t\"appid\"",
        );
        assert_eq!(steam.look(&folder.0, true, 0, |_| false).len(), 2);
        for app in ["70", "228980"] {
            keep(&folder, app, "StateFlags=4 SizeOnDisk=9");
        }
        assert!(steam.look(&folder.0, true, 0, |_| false).is_empty());
        for one in &found {
            let ended = steam.ended(one).unwrap();
            assert_eq!(ended.stage, Stage::Done);
            assert_eq!(ended.open == Open::Game, one.id == "steam:70");
        }
        fs::remove_file(folder.0.join(r"steamapps\appmanifest_70.acf")).unwrap();
        fs::remove_file(folder.0.join(r"steamapps\appmanifest_228980.acf")).unwrap();
        steam.look(&folder.0, true, 0, |_| false);
        assert!(found.iter().all(|one| steam.ended(one).is_none()));
    }
}
