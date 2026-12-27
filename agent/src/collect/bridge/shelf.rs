use super::updates::{self, Asset};
use crate::actions::{Actions, CREATE_NO_WINDOW};
use crate::collect::personal::{self, plain};
use crate::collect::program;
use crate::config::Config;
use crate::download::{Wanted, download};
use crate::registry::Registry;
use crate::{icons, log};
use serde::Deserialize;
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{env, fs, io, thread};

const LIST: &str = "mods.json";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Deserialize)]
struct Offer {
    id: String,
    name: String,
    about: String,
    icon: String,
    version: String,
    size: u64,
    #[serde(skip)]
    asset: Option<Asset>,
}

#[derive(Default)]
struct Shelf {
    offers: Option<Vec<Offer>>,
    getting: Option<(String, u64)>,
    trouble: Option<String>,
}

static SHELF: Mutex<Shelf> = Mutex::new(Shelf {
    offers: None,
    getting: None,
    trouble: None,
});

fn waiting(config: &Config) -> PathBuf {
    config.folder().join("mods-next")
}

fn read() -> Result<Vec<Offer>, String> {
    let release = updates::release(&format!("tags/v{VERSION}"))?
        .ok_or_else(|| format!("No mods are published for Slate {VERSION} yet"))?;
    let list = updates::asset(&release, LIST)
        .ok_or_else(|| format!("No mods are published for Slate {VERSION} yet"))?;
    let mut offers = serde_json::from_slice::<Vec<Offer>>(&updates::fetch(&list)?)
        .map_err(|_| "The list of mods cannot be read")?;
    for one in &mut offers {
        one.asset = updates::asset(&release, &format!("{}.zip", one.id));
    }
    offers.retain(|one| plain(&one.id) && one.asset.is_some());
    Ok(offers)
}

pub fn look() {
    if SHELF.lock().unwrap().offers.is_some() {
        return;
    }
    let read = read();
    let mut shelf = SHELF.lock().unwrap();
    match read {
        Ok(offers) => (shelf.offers, shelf.trouble) = (Some(offers), None),
        Err(why) => shelf.trouble = Some(why),
    }
}

pub fn state(config: &Config) -> Value {
    let shelf = SHELF.lock().unwrap();
    let here = |id: &str| {
        config
            .personal()
            .iter()
            .find(|one| one.id == id)
            .map(|one| one.version())
    };
    json!({
        "offers": shelf.offers.iter().flatten().map(|one| json!({
            "id": one.id,
            "name": one.name,
            "about": one.about,
            "icon": icons::named(&one.icon),
            "version": one.version,
            "size": one.size,
            "here": here(&one.id),
        })).collect::<Vec<_>>(),
        "getting": shelf.getting.as_ref().map(|(id, done)| json!({"id": id, "done": done})),
        "trouble": shelf.trouble,
    })
}

fn unpack(packed: &Path, into: &Path) -> Result<(), String> {
    let unsaved = |error: io::Error| format!("The mod was not unpacked: {error}");
    let part = into.with_extension("part");
    for old in [into, &part] {
        if old.exists() {
            fs::remove_dir_all(old).map_err(unsaved)?;
        }
    }
    fs::create_dir_all(&part).map_err(unsaved)?;
    let system = env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let done = Command::new(Path::new(&system).join("System32").join("tar.exe"))
        .arg("-xf")
        .arg(packed)
        .arg("-C")
        .arg(&part)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(unsaved)?;
    if done.success() && part.join("mod.json").is_file() {
        return fs::rename(part, into).map_err(unsaved);
    }
    let _ = fs::remove_dir_all(part);
    Err("The mod was not unpacked".to_owned())
}

fn bring(config: &Config, offer: &Offer, told: &impl Fn()) -> Result<(), String> {
    let folder = waiting(config);
    let packed = folder.join(format!("{}.zip", offer.id));
    let asset = offer.asset.as_ref().ok_or("That mod is not published")?;
    let wanted = Wanted {
        name: &offer.name,
        address: &asset.address,
        sha256: &asset.sha256,
        size: offer.size,
    };
    download(&wanted, &packed, |done| {
        SHELF.lock().unwrap().getting = Some((offer.id.clone(), done));
        told();
    })?;
    let unpacked = unpack(&packed, &folder.join(&offer.id));
    let _ = fs::remove_file(packed);
    unpacked
}

pub fn get(
    actions: &Arc<Actions>,
    id: &str,
    told: impl Fn() + Send + 'static,
) -> Result<(), String> {
    let mut shelf = SHELF.lock().unwrap();
    if shelf.getting.is_some() {
        return Err("Another mod is still on its way".to_owned());
    }
    let offer = shelf
        .offers
        .iter()
        .flatten()
        .find(|one| one.id == id)
        .cloned()
        .ok_or("That mod is not published")?;
    (shelf.getting, shelf.trouble) = (Some((offer.id.clone(), 0)), None);
    let actions = actions.clone();
    thread::spawn(move || {
        let done = bring(actions.config(), &offer, &told).and_then(|()| {
            personal::swap(&actions, &offer.id, || place(actions.config(), &offer.id))
                .map_err(|error| format!("The mod was not put in its place: {error}"))
        });
        let mut shelf = SHELF.lock().unwrap();
        shelf.getting = None;
        shelf.trouble = done.err();
        drop(shelf);
        told();
    });
    Ok(())
}

pub fn remove(actions: &Actions, id: &str) -> Result<(), String> {
    let config = actions.config();
    if !config
        .personal()
        .iter()
        .any(|one| one.id == id && one.is_program())
    {
        return Err(format!("unknown mod {id}"));
    }
    let marked = waiting(config).join(id);
    let leaving = marked.with_extension("leaving");
    let unmarked = |error: io::Error| format!("The mod was not removed: {error}");
    if marked.exists() {
        fs::remove_dir_all(&marked).map_err(unmarked)?;
    }
    fs::create_dir_all(&leaving).map_err(unmarked)?;
    program::leave(id).inspect_err(|_| {
        let _ = fs::remove_dir(&leaving);
    })?;
    fs::rename(&leaving, &marked).map_err(unmarked)?;
    personal::swap(actions, id, || {
        place(config, id)
            .inspect_err(|_| {
                let _ = fs::remove_dir(&marked);
            })
            .map(|()| config.forget(id))
    })
    .map_err(unmarked)
}

fn insist(does: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match does() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(_) if tries < 20 => {
                tries += 1;
                thread::sleep(Duration::from_millis(300));
            }
            done => return done,
        }
    }
}

pub fn leave(config: &Arc<Config>) -> io::Result<Vec<String>> {
    let mut registry = Registry::new(Arc::default(), config.clone());
    personal::register(&mut registry);
    let left = program::leave_all(&registry.hub, config);
    for one in config.personal().iter().filter(|one| one.is_program()) {
        if left.iter().all(|(id, _)| *id != one.id) {
            let place = config.folder().join("mods").join(&one.id);
            insist(|| fs::remove_dir_all(&place))?;
        }
    }
    Ok(left.into_iter().map(|(_, why)| why).collect())
}

fn put(next: &Path, place: &Path) -> io::Result<bool> {
    let before = next.with_extension("before");
    if before.exists() {
        if place.exists() {
            fs::remove_dir_all(&before)?;
        } else {
            insist(|| fs::rename(&before, place))?;
        }
    }
    let is_new = !place.join("mod.json").exists();
    let removed = fs::read_dir(next)?.next().is_none();
    insist(|| fs::rename(place, &before))?;
    insist(|| {
        if removed {
            fs::remove_dir(next)
        } else {
            fs::rename(next, place)
        }
    })
    .inspect_err(|_| {
        let _ = fs::rename(&before, place);
    })?;
    let _ = fs::remove_dir_all(before);
    Ok(is_new && !removed)
}

fn place(config: &Config, id: &str) -> io::Result<()> {
    let places = config.folder().join("mods");
    fs::create_dir_all(&places)?;
    if put(&waiting(config).join(id), &places.join(id))? {
        config.update(|settings| {
            settings.introduce(&[id]);
            settings.switch(id, true);
        })?;
    }
    let _ = fs::remove_dir(waiting(config));
    Ok(())
}

pub fn settle(config: &Config) {
    let folder = waiting(config);
    for next in fs::read_dir(&folder).into_iter().flatten().flatten() {
        let id = next.file_name().to_string_lossy().into_owned();
        if !next.path().is_dir() || !plain(&id) {
            if id
                .strip_suffix(".before")
                .is_some_and(|id| folder.join(id).exists())
            {
                continue;
            }
            let _ = fs::remove_file(next.path()).or_else(|_| fs::remove_dir_all(next.path()));
            continue;
        }
        if let Err(why) = place(config, &id) {
            log::write(&format!("The mod {id} was not put in its place: {why}"));
        }
    }
    let _ = fs::remove_dir(folder);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mod_is_put_in_place_replaced_with_its_data_kept_and_removed() {
        let folder = env::temp_dir().join(format!("slate-shelf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let config = Config::at(folder.clone()).unwrap();
        let (next, place) = (
            waiting(&config).join("lamps"),
            folder.join("mods").join("lamps"),
        );
        let arrive = |version: &str| {
            fs::create_dir_all(&next).unwrap();
            fs::write(next.join("mod.json"), version).unwrap();
            settle(&config);
        };
        arrive("one");
        assert!(config.allows("lamps") && !waiting(&config).exists());
        let learned = folder.join("mods-data").join("lamps").join("learned");
        fs::create_dir_all(learned.parent().unwrap()).unwrap();
        fs::write(&learned, "words").unwrap();
        fs::write(place.join("old.dll"), "").unwrap();
        config
            .update(|settings| settings.switch("lamps", false))
            .unwrap();
        arrive("two");
        assert_eq!(fs::read(place.join("mod.json")).unwrap(), b"two");
        assert!(!place.join("old.dll").exists() && !config.allows("lamps"));
        fs::create_dir_all(waiting(&config).join("lamps.part")).unwrap();
        settle(&config);
        assert_eq!(fs::read(place.join("mod.json")).unwrap(), b"two");
        assert!(!waiting(&config).exists());
        fs::create_dir_all(&next).unwrap();
        fs::write(next.join("mod.json"), "three").unwrap();
        fs::rename(&place, next.with_extension("before")).unwrap();
        settle(&config);
        assert_eq!(fs::read(place.join("mod.json")).unwrap(), b"three");
        assert!(!waiting(&config).exists() && !config.allows("lamps"));
        fs::create_dir_all(&next).unwrap();
        settle(&config);
        assert!(!place.exists() && !waiting(&config).exists());
        assert_eq!(fs::read(learned).unwrap(), b"words");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_packed_mod_is_unpacked_only_when_it_is_one() {
        let folder = env::temp_dir().join(format!("slate-packed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("in")).unwrap();
        fs::write(folder.join("in").join("mod.json"), "{}").unwrap();
        fs::write(folder.join("in").join("other"), "").unwrap();
        let pack = |name: &str, file: &str| {
            let place = folder.join(name);
            let packed = Command::new("C:\\Windows\\System32\\tar.exe")
                .args(["-a", "-cf"])
                .arg(&place)
                .arg("-C")
                .arg(folder.join("in"))
                .arg(file)
                .status()
                .unwrap();
            assert!(packed.success());
            place
        };
        let into = folder.join("out");
        assert_eq!(unpack(&pack("good.zip", "mod.json"), &into), Ok(()));
        assert!(into.join("mod.json").is_file());
        assert!(unpack(&pack("bad.zip", "other"), &into).is_err());
        assert!(!into.exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
