use super::loudness;
use super::player::Source;
use super::recycle::{self, Thrown, free};
use super::starters;
use super::store::Store;
use crate::collect::{audio, process};
use crate::config::Config;
use crate::server::{hex, random};
use crate::services::{Account, Entry};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, Metadata};
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};
use windows::Win32::Foundation::ERROR_CANCELLED;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Music, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
    KF_FLAG_DEFAULT, SHGetKnownFolderPath, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::PWSTR;

pub const SERVICE: &str = "sound";
const USUAL_VOLUME: u32 = 80;
const TYPES: [&str; 6] = ["mp3", "wav", "m4a", "aac", "wma", "flac"];
const MOST: usize = 500;
const UNSEEN: u32 = 0x2 | 0x4;
const NOT_HERE: u32 = 0x1000 | 0x0004_0000 | 0x0040_0000;
const LINKED_AGE: Duration = Duration::from_secs(30);
const UNDOING: Duration = Duration::from_secs(30);
const LETTING_GO: Duration = Duration::from_secs(2);

type Values = BTreeMap<String, String>;

pub fn volume(values: &Values) -> u32 {
    values
        .get("volume")
        .and_then(|volume| volume.parse().ok())
        .map_or(USUAL_VOLUME, |volume: u32| volume.min(100))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Stamp {
    size: u64,
    modified: u64,
}

impl Stamp {
    fn of(about: &Metadata) -> Self {
        Self {
            size: about.len(),
            modified: about
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |time| time.as_millis() as u64),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Level {
    stamp: Stamp,
    pub gain: Option<f32>,
    pub length: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    id: String,
    path: String,
    stamp: Stamp,
    values: Values,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    folder: Option<PathBuf>,
    call: bool,
    order: Vec<String>,
    files: Vec<File>,
    levels: BTreeMap<String, Level>,
}

#[derive(Clone, Debug, Default)]
struct Found {
    path: String,
    stamp: Stamp,
    away: bool,
}

#[derive(Default)]
struct Seen {
    files: Vec<Found>,
    others: usize,
    more: usize,
}

impl Seen {
    fn take(&mut self, path: String, about: &Metadata) {
        if about.len() == 0 {
            return;
        }
        if !playable(&path) {
            self.others += 1;
        } else if self.files.len() == MOST {
            self.more += 1;
        } else {
            self.files.push(Found {
                path,
                stamp: Stamp::of(about),
                away: about.file_attributes() & NOT_HERE != 0,
            });
        }
    }
}

#[derive(Clone)]
pub struct Sound {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub volume: u32,
    pub output: String,
    pub group: String,
    pub path: PathBuf,
    pub linked: bool,
    pub level: Option<Level>,
    stamp: Option<Stamp>,
    away: bool,
}

impl Sound {
    fn new(id: &str, values: &Values, path: PathBuf) -> Self {
        let text = |key: &str| values.get(key).cloned().unwrap_or_default();
        Self {
            id: id.to_owned(),
            name: Some(text("name"))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }),
            icon: text("icon"),
            volume: volume(values),
            output: text("output"),
            group: String::new(),
            path,
            linked: false,
            level: None,
            stamp: None,
            away: false,
        }
    }
}

enum Gone {
    File(Thrown),
    Linked(Entry),
}

pub struct Folder {
    config: Arc<Config>,
    kept: Store<Kept>,
    usual: PathBuf,
    hands: Mutex<()>,
    seen: Mutex<Seen>,
    gone: Mutex<Option<(Instant, String, Gone)>>,
    measuring: AtomicBool,
    linked_at: Mutex<Option<Instant>>,
}

fn playable(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, kind)| TYPES.iter().any(|known| kind.eq_ignore_ascii_case(known)))
}

fn listed(folder: &Path) -> Vec<(String, Metadata)> {
    let mut found = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            Some((
                entry.file_name().into_string().ok()?,
                entry.metadata().ok()?,
            ))
        })
        .filter(|(name, about)| {
            !name.starts_with('.') && about.file_attributes() & UNSEEN == 0 && !about.is_symlink()
        })
        .collect::<Vec<_>>();
    found.sort_by_key(|(name, _)| name.to_lowercase());
    found
}

fn scan(folder: &Path) -> Seen {
    let mut seen = Seen::default();
    for (name, about) in listed(folder) {
        if !about.is_dir() {
            seen.take(name, &about);
            continue;
        }
        for (inside, about) in listed(&folder.join(&name)) {
            if !about.is_dir() {
                seen.take(format!("{name}\\{inside}"), &about);
            }
        }
    }
    seen
}

fn settle(files: &mut Vec<File>, found: &[Found]) -> bool {
    let places = files
        .iter()
        .enumerate()
        .map(|(at, file)| (file.path.to_lowercase(), at))
        .collect::<HashMap<_, _>>();
    let at_place = |one: &Found| places.get(&one.path.to_lowercase()).copied();
    let mut taken = HashSet::new();
    let mut left = found
        .iter()
        .filter(|one| {
            let same = at_place(one)
                .filter(|at| files[*at].path == one.path && files[*at].stamp == one.stamp);
            same.is_none_or(|at| !taken.insert(at))
        })
        .collect::<Vec<_>>();
    if left.is_empty() {
        return false;
    }
    let mut renamed = HashMap::<(u64, u64), Vec<usize>>::new();
    for (at, file) in files.iter().enumerate() {
        if !taken.contains(&at) {
            renamed
                .entry((file.stamp.size, file.stamp.modified))
                .or_default()
                .push(at);
        }
    }
    let mut own = |files: &mut Vec<File>, one: &Found, at: Option<usize>| {
        let Some(at) = at.filter(|at| taken.insert(*at)) else {
            return true;
        };
        files[at].path.clone_from(&one.path);
        files[at].stamp = one.stamp;
        false
    };
    left.retain(|one| {
        let at = renamed
            .get_mut(&(one.stamp.size, one.stamp.modified))
            .and_then(Vec::pop);
        own(files, one, at)
    });
    left.retain(|one| own(files, one, at_place(one)));
    let claimed = found
        .iter()
        .map(|one| one.path.to_lowercase())
        .collect::<HashSet<_>>();
    let mut at = 0;
    files.retain(|file| {
        at += 1;
        taken.contains(&(at - 1)) || !claimed.contains(&file.path.to_lowercase())
    });
    files.extend(left.into_iter().map(|one| File {
        id: fresh(),
        path: one.path.clone(),
        stamp: one.stamp,
        values: Values::new(),
    }));
    true
}

fn fresh() -> String {
    hex(&random::<6>().expect("Windows gives random bytes"))
}

fn clean(typed: &str) -> String {
    typed
        .chars()
        .filter(|letter| !letter.is_control() && !r#"<>:"/\|?*"#.contains(*letter))
        .collect::<String>()
        .trim_matches(|letter: char| letter == '.' || letter.is_whitespace())
        .to_owned()
}

fn patiently(mut act: impl FnMut() -> io::Result<()>) -> Result<(), String> {
    let started = Instant::now();
    loop {
        match act() {
            Err(error)
                if error.kind() != io::ErrorKind::NotFound && started.elapsed() < LETTING_GO =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            done => return done.map_err(|error| format!("Windows did not do it: {error}")),
        }
    }
}

fn taken(text: PWSTR) -> Option<PathBuf> {
    unsafe {
        let path = text.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(text.0.cast()));
        path
    }
}

fn pick_folder() -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        match dialog.Show(Some(GetForegroundWindow())) {
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
            shown => {
                shown?;
                Ok(taken(
                    dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?,
                ))
            }
        }
    }
}

impl Folder {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            usual: unsafe { SHGetKnownFolderPath(&FOLDERID_Music, KF_FLAG_DEFAULT, None) }
                .ok()
                .and_then(taken)
                .unwrap_or_else(|| config.folder().to_owned())
                .join("Sounds"),
            kept: Store::at(config.folder().join("sounds.json")),
            config,
            hands: Mutex::default(),
            seen: Mutex::default(),
            gone: Mutex::default(),
            measuring: AtomicBool::default(),
            linked_at: Mutex::default(),
        }
    }

    pub fn place(&self) -> PathBuf {
        self.kept
            .read(|kept| kept.folder.clone())
            .unwrap_or_else(|| self.usual.clone())
    }

    pub fn is_usual(&self) -> bool {
        self.kept.read(|kept| kept.folder.is_none())
    }

    pub fn left_out(&self) -> (usize, usize) {
        let seen = self.seen.lock().unwrap();
        (seen.others, seen.more)
    }

    pub fn in_call(&self) -> bool {
        self.kept.read(|kept| kept.call)
    }

    pub fn hear_in_call(&self, on: bool) -> Result<(), String> {
        self.kept.update(|kept| kept.call = on)
    }

    fn linked(&self) -> Vec<Account> {
        self.config.accounts(SERVICE)
    }

    pub fn sounds(&self) -> Vec<Sound> {
        let folder = self.place();
        let mut all = self
            .linked()
            .iter()
            .map(|account| Sound {
                linked: true,
                ..Sound::new(
                    &account.id,
                    account.values(),
                    PathBuf::from(account.text("file").trim_matches('"')),
                )
            })
            .collect::<Vec<_>>();
        let seen = self.seen.lock().unwrap();
        self.kept.read(|kept| {
            let files = kept
                .files
                .iter()
                .map(|file| (file.path.as_str(), file))
                .collect::<HashMap<_, _>>();
            all.extend(seen.files.iter().filter_map(|one| {
                let file = files.get(one.path.as_str())?;
                Some(Sound {
                    group: one
                        .path
                        .rsplit_once('\\')
                        .map_or("", |(group, _)| group)
                        .to_owned(),
                    stamp: Some(one.stamp),
                    away: one.away,
                    ..Sound::new(&file.id, &file.values, folder.join(&one.path))
                })
            }));
            let order = kept
                .order
                .iter()
                .enumerate()
                .map(|(at, id)| (id.as_str(), at))
                .collect::<HashMap<_, _>>();
            all.sort_by_cached_key(|sound| {
                order.get(sound.id.as_str()).copied().unwrap_or(usize::MAX)
            });
            for sound in &mut all {
                sound.level = kept.levels.get(&sound.id).copied();
            }
        });
        all
    }

    pub fn look(&self) -> Vec<Sound> {
        let hands = self.hands.lock().unwrap();
        self.refresh();
        drop(hands);
        self.sounds()
    }

    fn refresh(&self) {
        let folder = self.place();
        let seen = scan(&folder);
        let joining = self
            .linked()
            .into_iter()
            .filter_map(|account| {
                let file = account.text("file").trim_matches('"');
                let one = seen.files.iter().find(|one| {
                    folder
                        .join(&one.path)
                        .as_os_str()
                        .eq_ignore_ascii_case(file)
                })?;
                Some((one.path.clone(), account))
            })
            .collect::<Vec<_>>();
        let done = self.kept.settle(|kept| {
            for (path, account) in &joining {
                let mut values = account.values().clone();
                values.remove("file");
                kept.files.retain(|file| file.path != *path);
                kept.files.push(File {
                    id: account.id.clone(),
                    path: path.clone(),
                    stamp: Stamp::default(),
                    values,
                });
            }
            settle(&mut kept.files, &seen.files) || !joining.is_empty()
        });
        *self.seen.lock().unwrap() = seen;
        let done = done.and_then(|()| match joining.is_empty() {
            true => Ok(()),
            false => self.forget_linked(|id| joining.iter().any(|(_, account)| account.id == id)),
        });
        if let Err(why) = done {
            crate::log::write(&format!("sounds: {why}"));
        }
    }

    fn forget_linked(&self, which: impl Fn(&str) -> bool) -> Result<(), String> {
        self.config
            .update(|settings| {
                if let Some(sounds) = settings.services.get_mut(SERVICE) {
                    sounds.retain(|sound| !which(&sound.id));
                }
            })
            .map_err(|error| format!("The settings were not saved: {error}"))
    }

    pub fn find(&self, id: &str) -> Result<Sound, String> {
        self.sounds()
            .into_iter()
            .find(|sound| sound.id == id)
            .ok_or_else(|| "That sound is gone".to_owned())
    }

    pub fn set(&self, id: &str, key: &str, value: &str) -> Result<(), String> {
        if let Some(account) = self.linked().iter().find(|account| account.id == id) {
            return self.config.remember(account, key, value);
        }
        self.kept.update(|kept| {
            if let Some(file) = kept.files.iter_mut().find(|file| file.id == id) {
                if value.is_empty() {
                    file.values.remove(key);
                } else {
                    file.values.insert(key.to_owned(), value.to_owned());
                }
            }
        })
    }

    pub fn place_before(&self, id: &str, before: &str) -> Result<(), String> {
        let mut order = self
            .sounds()
            .into_iter()
            .map(|sound| sound.id)
            .filter(|one| one != id)
            .collect::<Vec<_>>();
        let at = order
            .iter()
            .position(|one| one == before)
            .unwrap_or(order.len());
        order.insert(at, id.to_owned());
        self.kept.update(|kept| kept.order = order)
    }

    pub fn group(&self, id: &str, group: &str) -> Result<String, String> {
        let hands = self.hands.lock().unwrap();
        let sound = self.find(id)?;
        if sound.linked {
            return Err(format!(
                "{} is kept outside the folder, so it cannot join a group",
                sound.name
            ));
        }
        let group = clean(group);
        if group == sound.group {
            return Ok(String::new());
        }
        let folder = self.place();
        let to = free(
            &folder
                .join(&group)
                .join(sound.path.file_name().unwrap_or_default()),
        );
        fs::create_dir_all(folder.join(&group))
            .map_err(|error| format!("The group was not made: {error}"))?;
        patiently(|| fs::rename(&sound.path, &to))?;
        self.tidy(&sound);
        self.refresh();
        drop(hands);
        Ok(if group.is_empty() {
            format!("{} is in no group", sound.name)
        } else {
            format!("{} is in {group}", sound.name)
        })
    }

    fn tidy(&self, sound: &Sound) {
        if !sound.group.is_empty() {
            let _ = fs::remove_dir(self.place().join(&sound.group));
        }
    }

    fn made(&self, group: &str) -> Result<PathBuf, String> {
        let folder = self.place().join(clean(group));
        fs::create_dir_all(&folder)
            .map_err(|error| format!("{} cannot be used: {error}", folder.display()))?;
        Ok(folder)
    }

    fn forget_place(&self, path: &Path) -> Result<(), String> {
        let folder = self.place();
        self.kept.update(|kept| {
            kept.files.retain(|file| {
                !folder
                    .join(&file.path)
                    .as_os_str()
                    .eq_ignore_ascii_case(path)
            });
        })
    }

    pub fn add(&self, name: &str, group: &str, bytes: &[u8]) -> Result<String, String> {
        if !playable(name) {
            return Err(format!(
                "Slate cannot play {name}. It plays MP3, WAV, M4A, AAC, WMA and FLAC files"
            ));
        }
        let (stem, kind) = name.rsplit_once('.').unwrap_or_default();
        let stem = Some(clean(stem))
            .filter(|stem| !stem.is_empty())
            .unwrap_or_else(|| "Sound".to_owned());
        let _hands = self.hands.lock().unwrap();
        let folder = self.made(group)?;
        let draft = folder.join(format!(".{}.{kind}", fresh()));
        let written = fs::write(&draft, bytes).map_err(|error| error.to_string());
        let checked = written.and_then(|()| {
            Source::open(&draft.to_string_lossy())
                .and_then(|source| source.read())
                .map_err(|_| "Windows cannot play it".to_owned())
        });
        let to = free(&folder.join(format!("{stem}.{kind}")));
        let done = checked
            .and_then(|_| self.forget_place(&to))
            .and_then(|()| patiently(|| fs::rename(&draft, &to)));
        if let Err(why) = done {
            let _ = patiently(|| fs::remove_file(&draft));
            return Err(format!("{name} was not added. {why}"));
        }
        self.refresh();
        Ok(format!("{stem} is on the soundboard"))
    }

    pub fn start(&self) -> Result<String, String> {
        let _hands = self.hands.lock().unwrap();
        let folder = self.made("")?;
        for (name, icon, wave) in starters::all() {
            let to = folder.join(format!("{name}.wav"));
            if to.exists() {
                continue;
            }
            self.forget_place(&to)?;
            self.kept.update(|kept| {
                kept.files.push(File {
                    id: fresh(),
                    path: format!("{name}.wav"),
                    values: [("icon".to_owned(), icon.to_owned())].into(),
                    ..Default::default()
                });
            })?;
            fs::write(&to, wave).map_err(|error| format!("{name} was not made: {error}"))?;
        }
        self.refresh();
        Ok("Five sounds are on the soundboard".to_owned())
    }

    pub fn remove(&self, id: &str) -> Result<String, String> {
        let _hands = self.hands.lock().unwrap();
        let sound = self.find(id)?;
        let (gone, said) = if sound.linked {
            let entry = self
                .linked()
                .into_iter()
                .find(|account| account.id == id)
                .map(|account| Entry {
                    id: account.id.clone(),
                    values: account.values().clone(),
                })
                .ok_or("That sound is gone")?;
            self.forget_linked(|one| one == id)?;
            let said = format!("{} is removed. Its file stays where it is", sound.name);
            (Some(Gone::Linked(entry)), said)
        } else {
            let thrown = recycle::throw(&sound.path, LETTING_GO)?;
            self.tidy(&sound);
            self.refresh();
            let said = format!("{} is in the recycle bin", sound.name);
            (thrown.map(Gone::File), said)
        };
        *self.gone.lock().unwrap() = gone.map(|gone| (Instant::now(), sound.name, gone));
        Ok(said)
    }

    pub fn undoable(&self) -> Option<String> {
        self.gone
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(at, ..)| at.elapsed() < UNDOING)
            .map(|(_, name, _)| name.clone())
    }

    pub fn undo(&self) -> Result<String, String> {
        let _hands = self.hands.lock().unwrap();
        let mut held = self.gone.lock().unwrap();
        let (_, name, gone) = held.as_ref().ok_or("There is nothing to bring back")?;
        match gone {
            Gone::File(thrown) => {
                thrown.back()?;
            }
            Gone::Linked(entry) => self
                .config
                .update(|settings| {
                    settings
                        .services
                        .entry(SERVICE.to_owned())
                        .or_default()
                        .push(entry.clone());
                })
                .map_err(|error| format!("The settings were not saved: {error}"))?,
        }
        let said = format!("{name} is back");
        *held = None;
        drop(held);
        self.refresh();
        Ok(said)
    }

    pub fn open(&self) -> Result<String, String> {
        process::show_in_explorer(
            &format!("\"{}\"", self.made("")?.display()),
            "The folder of your sounds",
        )
    }

    pub fn choose(&self) -> Result<String, String> {
        let picked = std::thread::spawn(pick_folder)
            .join()
            .map_err(|_| "Windows did not show its folders".to_owned())?
            .map_err(|error| error.message())?;
        let Some(folder) = picked else {
            return Ok(String::new());
        };
        self.use_folder(Some(folder))
    }

    pub fn use_folder(&self, folder: Option<PathBuf>) -> Result<String, String> {
        let _hands = self.hands.lock().unwrap();
        self.kept.update(|kept| kept.folder = folder)?;
        self.refresh();
        Ok(format!("Your sounds are in {}", self.place().display()))
    }

    pub fn measure(self: &Arc<Self>, sounds: &[Sound]) {
        let is_due = |sound: &Sound| {
            !sound.away
                && sound
                    .stamp
                    .is_some_and(|stamp| sound.level.is_none_or(|level| level.stamp != stamp))
        };
        let linked_due = sounds.iter().any(|sound| sound.linked)
            && self
                .linked_at
                .lock()
                .unwrap()
                .is_none_or(|at| at.elapsed() > LINKED_AGE);
        if !(linked_due || sounds.iter().any(is_due)) || self.measuring.swap(true, Ordering::AcqRel)
        {
            return;
        }
        *self.linked_at.lock().unwrap() = Some(Instant::now());
        let own = self.clone();
        let due = sounds
            .iter()
            .filter(|sound| sound.linked || is_due(sound))
            .cloned()
            .collect::<Vec<_>>();
        std::thread::spawn(move || {
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
            audio::prepare();
            for sound in due {
                if let Err(why) = own.weigh(&sound) {
                    crate::log::write(&format!("sounds: {why}"));
                }
            }
            own.measuring.store(false, Ordering::Release);
        });
    }

    fn weigh(&self, sound: &Sound) -> Result<(), String> {
        let about = fs::metadata(&sound.path);
        let stamp = about.as_ref().map(Stamp::of).unwrap_or_default();
        if sound.level.is_some_and(|level| level.stamp == stamp) {
            return Ok(());
        }
        let source = about
            .ok()
            .and_then(|_| Source::open(&sound.path.to_string_lossy()).ok());
        let level = Level {
            stamp,
            length: source.as_ref().and_then(|source| source.length),
            gain: source.and_then(|source| loudness::gain(&source).ok()),
        };
        self.kept.update(|kept| {
            kept.levels.insert(sound.id.clone(), level);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench {
        root: PathBuf,
        folder: Folder,
    }

    impl Bench {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("slate-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("sounds")).unwrap();
            let folder = Self::opened(&root);
            folder.use_folder(Some(root.join("sounds"))).unwrap();
            Self { root, folder }
        }

        fn opened(root: &Path) -> Folder {
            Folder::new(Arc::new(Config::at(root.join("settings")).unwrap()))
        }

        fn write(&self, path: &str, text: &str) -> PathBuf {
            let path = self.root.join("sounds").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }

        fn names(&self) -> Vec<String> {
            self.folder
                .look()
                .iter()
                .map(|sound| sound.name.clone())
                .collect()
        }

        fn id(&self, name: &str) -> String {
            self.folder
                .look()
                .iter()
                .find(|sound| sound.name == name)
                .unwrap_or_else(|| panic!("{name} is not there"))
                .id
                .clone()
        }

        fn link(&self, id: &str, name: &str, file: &Path) {
            self.folder
                .config
                .update(|settings| {
                    settings
                        .services
                        .entry(SERVICE.to_owned())
                        .or_default()
                        .push(Entry {
                            id: id.to_owned(),
                            values: [
                                ("name", name),
                                ("volume", "35"),
                                ("file", &file.to_string_lossy()),
                            ]
                            .map(|(key, value)| (key.to_owned(), value.to_owned()))
                            .into(),
                        });
                })
                .unwrap();
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_file_in_the_folder_is_a_sound_at_once() {
        let bench = Bench::new("folder");
        assert!(bench.names().is_empty());
        bench.write("Horn.MP3", "a");
        bench.write("Animals\\cat.wav", "bb");
        bench.write("notes.txt", "x");
        bench.write(".draft.wav", "x");
        bench.write("empty.wav", "");
        bench.write("Animals\\Deeper\\dog.wav", "x");
        assert_eq!(bench.names(), ["cat", "Horn"]);
        assert_eq!(bench.folder.look()[0].group, "Animals");
        assert_eq!(bench.folder.left_out(), (1, 0));
        fs::remove_file(bench.root.join("sounds").join("Horn.MP3")).unwrap();
        assert_eq!(bench.names(), ["cat"]);
    }

    #[test]
    fn what_was_set_survives_renaming_the_file_and_starting_again() {
        let bench = Bench::new("renamed");
        let horn = bench.write("horn.mp3", "horn");
        let id = bench.id("horn");
        bench.folder.set(&id, "name", "Goal!").unwrap();
        bench.folder.set(&id, "volume", "30").unwrap();
        fs::create_dir_all(bench.root.join("sounds").join("Football")).unwrap();
        fs::rename(&horn, bench.root.join("sounds\\Football\\loud horn.mp3")).unwrap();
        bench.write("horn.mp3", "another one");
        let again = Bench::opened(&bench.root);
        let sounds = again.look();
        let goal = sounds.iter().find(|sound| sound.name == "Goal!").unwrap();
        assert_eq!((goal.id.as_str(), goal.volume), (id.as_str(), 30));
        assert_eq!(goal.group, "Football");
        let fresh = sounds.iter().find(|sound| sound.name == "horn").unwrap();
        assert_ne!(fresh.id, id);
        assert_eq!(sounds.len(), 2);
        again.set(&id, "name", "").unwrap();
        assert_eq!(again.find(&id).unwrap().name, "loud horn");
    }

    #[test]
    fn a_file_that_is_edited_or_only_changes_its_case_stays_the_same_sound() {
        let bench = Bench::new("edited");
        let horn = bench.write("horn.mp3", "horn");
        let id = bench.id("horn");
        bench.write("horn.mp3", "a longer horn");
        assert_eq!(bench.id("horn"), id);
        fs::rename(&horn, horn.with_file_name("Horn.mp3")).unwrap();
        assert_eq!(bench.id("Horn"), id);
    }

    #[test]
    fn sounds_that_were_set_up_with_a_path_stay_and_their_files_too() {
        let bench = Bench::new("linked");
        let far = bench.root.join("elsewhere.mp3");
        fs::write(&far, "far").unwrap();
        bench.link("old", "Applause", &far);
        bench.write("horn.mp3", "horn");
        assert_eq!(bench.names(), ["Applause", "horn"]);
        assert_eq!(bench.folder.find("old").unwrap().volume, 35);
        bench.folder.set("old", "volume", "60").unwrap();
        assert_eq!(bench.folder.find("old").unwrap().volume, 60);
        assert!(bench.folder.group("old", "Party").is_err());
        bench.folder.remove("old").unwrap();
        assert_eq!(bench.names(), ["horn"]);
        assert!(far.exists());
        assert_eq!(bench.folder.undoable().as_deref(), Some("Applause"));
        bench.folder.undo().unwrap();
        assert_eq!(bench.names(), ["Applause", "horn"]);
        assert!(bench.folder.undo().is_err());
    }

    #[test]
    fn a_path_inside_the_folder_becomes_one_of_its_sounds() {
        let bench = Bench::new("joined");
        let horn = bench.write("horn.mp3", "horn");
        bench.id("horn");
        bench.link(
            "old",
            "Goal!",
            Path::new(&horn.to_string_lossy().to_uppercase()),
        );
        assert_eq!(bench.names(), ["Goal!"]);
        let sound = bench.folder.find("old").unwrap();
        assert!(!sound.linked && sound.volume == 35);
        assert!(bench.folder.linked().is_empty());
        fs::rename(&horn, horn.with_file_name("goal.mp3")).unwrap();
        assert_eq!(bench.id("Goal!"), "old");
    }

    #[test]
    fn dragging_a_sound_keeps_the_others_in_order() {
        let bench = Bench::new("order");
        for name in ["a", "b", "c", "d"] {
            bench.write(&format!("{name}.mp3"), name);
        }
        let (a, d) = (bench.id("a"), bench.id("d"));
        bench.folder.place_before(&d, &bench.id("b")).unwrap();
        assert_eq!(bench.names(), ["a", "d", "b", "c"]);
        bench.folder.place_before(&a, "").unwrap();
        assert_eq!(bench.names(), ["d", "b", "c", "a"]);
        bench.write("aa.mp3", "new");
        assert_eq!(bench.names(), ["d", "b", "c", "a", "aa"]);
    }

    #[test]
    fn a_group_is_a_folder_and_goes_with_its_last_sound() {
        let bench = Bench::new("groups");
        bench.write("a.mp3", "a");
        bench.write("Party\\a.mp3", "aa");
        let id = bench.folder.look()[0].id.clone();
        bench.folder.group(&id, " Par?ty ").unwrap();
        let moved = bench.folder.find(&id).unwrap();
        assert_eq!(moved.group, "Party");
        assert!(bench.root.join("sounds\\Party\\a (2).mp3").exists());
        for sound in bench.folder.look() {
            bench.folder.group(&sound.id, "").unwrap();
        }
        assert!(!bench.root.join("sounds\\Party").exists());
        assert_eq!(bench.folder.look().len(), 2);
        assert!(bench.folder.group(&id, "..\\..\\up").is_ok());
        assert_eq!(bench.folder.find(&id).unwrap().group, "up");
    }

    #[test]
    fn only_what_windows_can_play_is_added() {
        let bench = Bench::new("added");
        audio::prepare();
        let (_, _, wave) = starters::all().into_iter().next().unwrap();
        assert!(
            bench
                .folder
                .add("a.txt", "", b"x")
                .unwrap_err()
                .contains("MP3")
        );
        assert!(bench.folder.add("broken.mp3", "", b"not a sound").is_err());
        assert!(bench.names().is_empty());
        assert!(listed(&bench.root.join("sounds")).is_empty());
        bench.folder.add("..\\Bell.wav", "Ringing", &wave).unwrap();
        bench.folder.add("Bell.wav", "Ringing", &wave).unwrap();
        assert_eq!(bench.names(), ["Bell (2)", "Bell"]);
        assert!(bench.root.join("sounds\\Ringing\\Bell.wav").exists());
        assert_eq!(fs::read_dir(bench.root.join("sounds")).unwrap().count(), 1);
    }

    #[test]
    fn a_deleted_sound_comes_back_with_what_was_set() {
        let bench = Bench::new("deleted");
        bench.write("Party\\horn.mp3", "horn");
        let id = bench.id("horn");
        bench.folder.set(&id, "name", "Goal!").unwrap();
        bench.folder.remove(&id).unwrap();
        assert!(bench.names().is_empty());
        assert_eq!(bench.folder.undoable().as_deref(), Some("Goal!"));
        bench.folder.undo().unwrap();
        assert_eq!(bench.names(), ["Goal!"]);
        assert_eq!(bench.folder.find(&id).unwrap().group, "Party");
    }

    #[test]
    fn the_first_sounds_are_made_once_and_weighed_quietly() {
        let bench = Bench::new("starters");
        bench.folder.start().unwrap();
        bench.folder.start().unwrap();
        let sounds = bench.folder.look();
        assert_eq!(sounds.len(), 5);
        assert!(sounds.iter().all(|sound| !sound.icon.is_empty()));
        audio::prepare();
        for sound in &sounds {
            bench.folder.weigh(sound).unwrap();
        }
        for sound in bench.folder.look() {
            let level = sound.level.unwrap();
            let gain = level.gain.unwrap();
            assert!((0.1..=1.5).contains(&gain), "{}: {gain}", sound.name);
            assert!(level.length.unwrap() > 100, "{}", sound.name);
        }
        bench.write("broken.mp3", "not a sound");
        let broken = bench.folder.find(&bench.id("broken")).unwrap();
        bench.folder.weigh(&broken).unwrap();
        let broken = bench.folder.find(&broken.id).unwrap();
        assert!(broken.level.unwrap().gain.is_none());
    }

    #[test]
    fn a_full_folder_is_looked_through_quickly() {
        let bench = Bench::new("many");
        for at in 0..MOST + 20 {
            bench.write(&format!("{at:03}.mp3"), &format!("{at}"));
        }
        assert_eq!(bench.folder.look().len(), MOST);
        assert_eq!(bench.folder.left_out(), (0, 20));
        let started = Instant::now();
        for _ in 0..10 {
            bench.folder.look();
        }
        let each = started.elapsed() / 10;
        println!("one look at {MOST} sounds takes {each:?}");
        assert!(each < Duration::from_millis(250), "{each:?}");
    }
}
