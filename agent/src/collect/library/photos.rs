use super::picture::{self, Frame};
use super::{agent, identifier, said, text, web_address};
use crate::apps::base64;
use crate::config::{Config, write};
use crate::registry::Registry;
use crate::server::hex;
use crate::services::{Account, Ask, Field, Service};
use ring::digest::{SHA256, digest};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, fs};

const FRESH: Duration = Duration::from_secs(300);
const MOST: usize = 5_000;
const DEPTH: usize = 6;
const LARGEST_FILE: u64 = 60 * 1024 * 1024;
const LARGEST_LIST: u64 = 32 * 1024 * 1024;
const KINDS: [&str; 8] = ["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "heic"];
const NOT_HERE: u32 = 0x1000 | 0x0004_0000 | 0x0040_0000;
const UNSEEN: u32 = 0x2 | 0x4;

pub static SERVICE: Service = Service {
    id: "photos",
    name: "Photo frame",
    about: "Pictures from folders on this PC or from an Immich album",
    group: "Media",
    help: "For folders, list one full path per line. For Immich, give its address, an API key and the name of an album. Pictures are shrunk on this PC before they are sent.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "source",
            title: "Pictures from",
            ask: Ask::Pick(sources),
            needed: true,
        },
        Field {
            key: "folders",
            title: "Folders",
            ask: Ask::Lines(r"C:\Users\you\Pictures\Frame"),
            needed: false,
        },
        Field {
            key: "subfolders",
            title: "Include folders inside them",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "address",
            title: "Immich address",
            ask: Ask::Text("http://server:2283"),
            needed: false,
        },
        Field {
            key: "key",
            title: "Immich API key",
            ask: Ask::Secret(""),
            needed: false,
        },
        Field {
            key: "album",
            title: "Immich album",
            ask: Ask::Text("Family"),
            needed: false,
        },
    ],
    topics: &[],
    check,
};

fn sources() -> Vec<(String, String)> {
    vec![
        ("folder".to_owned(), "Folders on this PC".to_owned()),
        ("immich".to_owned(), "An Immich album".to_owned()),
    ]
}

fn check(account: &Account) -> Result<String, String> {
    let found = Source::of(account)?.scan()?;
    Ok(format!("{} pictures found", found.len()))
}

#[derive(Clone, Debug)]
enum Place {
    File(PathBuf),
    Immich(String),
}

#[derive(Clone, Debug)]
struct Photo {
    name: String,
    place: Place,
}

enum Source {
    Folders(Vec<PathBuf>, bool),
    Immich {
        address: String,
        key: String,
        album: String,
    },
}

impl Source {
    fn of(account: &Account) -> Result<Self, String> {
        if account.text("source") == "immich" {
            let album = account.text("album");
            if album.is_empty() {
                return Err("Type the name of an Immich album".to_owned());
            }
            return Ok(Self::Immich {
                address: web_address(account, "address")?,
                key: account
                    .secret("key")
                    .ok_or("The Immich API key is missing")?,
                album: album.to_owned(),
            });
        }
        let folders = account
            .lines("folders")
            .into_iter()
            .map(PathBuf::from)
            .collect::<Vec<_>>();
        if folders.is_empty() {
            return Err("List at least one folder".to_owned());
        }
        for folder in &folders {
            allowed(folder)?;
        }
        Ok(Self::Folders(folders, account.on("subfolders")))
    }

    fn scan(&self) -> Result<Vec<(String, Photo)>, String> {
        let mut found = Vec::new();
        match self {
            Self::Folders(folders, deep) => {
                for folder in folders {
                    walk(folder, if *deep { DEPTH } else { 0 }, &mut found);
                }
            }
            Self::Immich {
                address,
                key,
                album,
            } => {
                let albums: Value = agent()
                    .get(format!("{address}/api/albums"))
                    .header("x-api-key", key)
                    .call()
                    .and_then(|mut reply| {
                        reply
                            .body_mut()
                            .with_config()
                            .limit(LARGEST_LIST)
                            .read_json()
                    })
                    .map_err(|error| said("Immich", error))?;
                let album = albums
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|one| {
                        one["albumName"]
                            .as_str()
                            .is_some_and(|name| name.eq_ignore_ascii_case(album))
                    })
                    .map(|one| text(&one["id"]))
                    .ok_or_else(|| format!("Immich has no album called {album}"))?;
                let mut page = 1;
                while found.len() < MOST {
                    let reply: Value = agent()
                        .post(format!("{address}/api/search/metadata"))
                        .header("x-api-key", key)
                        .send_json(json!({"albumIds": [album], "type": "IMAGE", "size": 1000, "page": page}))
                        .and_then(|mut reply| {
                            reply.body_mut().with_config().limit(LARGEST_LIST).read_json()
                        })
                        .map_err(|error| said("Immich", error))?;
                    found.extend(
                        reply["assets"]["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|asset| {
                                let id = text(&asset["id"]);
                                let name = caption(Path::new(&text(&asset["originalFileName"])));
                                (
                                    mark(&id),
                                    Photo {
                                        name,
                                        place: Place::Immich(id),
                                    },
                                )
                            }),
                    );
                    if reply["assets"]["nextPage"].is_null() {
                        break;
                    }
                    page += 1;
                }
            }
        }
        found.truncate(MOST);
        if found.is_empty() {
            return Err("There are no pictures there".to_owned());
        }
        Ok(found)
    }

    fn picture(&self, photo: &Photo, frame: Frame) -> Result<Vec<u8>, String> {
        let unreadable = |_| format!("{} could not be opened", photo.name);
        match (&photo.place, self) {
            (Place::File(path), _) => picture::from_file(path, frame).map_err(unreadable),
            (Place::Immich(id), Self::Immich { address, key, .. }) => {
                let bytes = agent()
                    .get(format!("{address}/api/assets/{id}/thumbnail?size=preview"))
                    .header("x-api-key", key)
                    .call()
                    .and_then(|mut reply| {
                        reply
                            .body_mut()
                            .with_config()
                            .limit(LARGEST_FILE)
                            .read_to_vec()
                    })
                    .map_err(|error| said("Immich", error))?;
                picture::from_bytes(&bytes, frame).map_err(unreadable)
            }
            _ => Err("That picture is no longer in the frame".to_owned()),
        }
    }
}

fn allowed(folder: &Path) -> Result<(), String> {
    let shown = folder.display();
    if !folder.is_absolute() || folder.to_string_lossy().starts_with(r"\\") {
        return Err(format!("{shown} is not a full path on this PC"));
    }
    let real = fs::canonicalize(folder).map_err(|_| format!("{shown} does not exist"))?;
    let under = |name: &str| {
        env::var_os(name)
            .and_then(|path| fs::canonicalize(path).ok())
            .is_some_and(|path| real.starts_with(path))
    };
    let home = env::var_os("USERPROFILE").and_then(|path| fs::canonicalize(path).ok());
    if real.parent().is_none() || home.is_some_and(|home| home.starts_with(&real)) {
        return Err(format!("{shown} is too much. Choose a folder of pictures"));
    }
    if [
        "SystemRoot",
        "ProgramFiles",
        "ProgramData",
        "APPDATA",
        "LOCALAPPDATA",
    ]
    .into_iter()
    .any(under)
        && !under("TEMP")
    {
        return Err(format!(
            "{shown} belongs to Windows or an app. Choose a folder of pictures"
        ));
    }
    Ok(())
}

fn mark(of: &str) -> String {
    hex(&digest(&SHA256, of.as_bytes()).as_ref()[..8])
}

fn caption(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn walk(folder: &Path, depth: usize, found: &mut Vec<(String, Photo)>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut entries = entries.flatten().collect::<Vec<_>>();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        if found.len() >= MOST {
            return;
        }
        let Ok(about) = entry.metadata() else {
            continue;
        };
        if about.file_attributes() & UNSEEN != 0 || about.is_symlink() {
            continue;
        }
        let path = entry.path();
        if about.is_dir() {
            if depth > 0 {
                walk(&path, depth - 1, found);
            }
        } else if about.file_attributes() & NOT_HERE == 0
            && about.len() <= LARGEST_FILE
            && path
                .extension()
                .is_some_and(|kind| KINDS.iter().any(|known| kind.eq_ignore_ascii_case(known)))
        {
            found.push((
                mark(&path.to_string_lossy()),
                Photo {
                    name: caption(&path),
                    place: Place::File(path),
                },
            ));
        }
    }
}

struct Library {
    from: BTreeMap<String, String>,
    read: Instant,
    order: Vec<String>,
    photos: HashMap<String, Photo>,
}

struct Frames {
    config: Arc<Config>,
    library: Mutex<Option<Library>>,
}

impl Frames {
    fn hidden(&self) -> BTreeSet<String> {
        fs::read(self.config.folder().join("hidden-photos.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn keep_hidden(&self, hidden: &BTreeSet<String>) -> Result<(), String> {
        write(
            &self.config.folder().join("hidden-photos.json"),
            json!(hidden).to_string().as_bytes(),
        )
        .map_err(|error| format!("It was not saved: {error}"))
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        if action == "photos.unhide" {
            self.keep_hidden(&BTreeSet::new())?;
            return Ok("Hidden pictures are shown again".into());
        }
        let account = self
            .config
            .account("photos")
            .ok_or("Set up the photo frame in Slate on the PC, under Mods")?;
        let source = Source::of(&account)?;
        let settings = account.values();
        let stale = self.library.lock().unwrap().as_ref().is_none_or(|known| {
            known.from != *settings || action == "photos.list" && known.read.elapsed() > FRESH
        });
        if stale {
            let found = source.scan()?;
            *self.library.lock().unwrap() = Some(Library {
                from: settings.clone(),
                read: Instant::now(),
                order: found.iter().map(|(id, _)| id.clone()).collect(),
                photos: found.into_iter().collect(),
            });
        }
        let kept = self.library.lock().unwrap();
        let library = kept.as_ref().ok_or("There are no pictures there")?;
        match action {
            "photos.list" => {
                let hidden = self.hidden();
                let ids = library
                    .order
                    .iter()
                    .filter(|id| !hidden.contains(*id))
                    .collect::<Vec<_>>();
                Ok(json!({"ids": ids, "hidden": hidden.len()}))
            }
            "photos.picture" | "photos.hide" => {
                let id = identifier(message, "id")?;
                let photo = library
                    .photos
                    .get(id)
                    .ok_or("That picture is no longer in the frame")?
                    .clone();
                drop(kept);
                if action == "photos.hide" {
                    let mut hidden = self.hidden();
                    hidden.insert(id.to_owned());
                    self.keep_hidden(&hidden)?;
                    return Ok(format!("{} is hidden", photo.name).into());
                }
                let side = |key: &str| message[key].as_u64().unwrap_or(800).min(4096) as u32;
                let bytes = source.picture(
                    &photo,
                    Frame {
                        width: side("width"),
                        height: side("height"),
                        fill: message["fill"] == true,
                    },
                )?;
                Ok(json!({"image": base64(&bytes), "name": photo.name}))
            }
            _ => Err(format!("unknown photos action {action}")),
        }
    }
}

pub fn register(registry: &mut Registry) {
    let frames = Frames {
        config: registry.config.clone(),
        library: Mutex::default(),
    };
    registry.service(&SERVICE);
    registry.family("photos", &[], move |message| frames.act(message));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_from_the_chosen_folders_are_listed() {
        let folder = env::temp_dir().join(format!("slate-photos-{}", std::process::id()));
        fs::create_dir_all(folder.join("inner")).unwrap();
        for name in ["a.JPG", "notes.txt", "inner/b.png"] {
            fs::write(folder.join(name), "x").unwrap();
        }
        let names = |deep| {
            Source::Folders(vec![folder.clone()], deep)
                .scan()
                .unwrap()
                .into_iter()
                .map(|(_, photo)| photo.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(false), ["a"]);
        assert_eq!(names(true), ["a", "b"]);
        assert!(allowed(&folder).is_ok());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn whole_drives_system_folders_and_shares_are_refused() {
        for folder in [
            r"C:\",
            r"C:\Windows",
            r"C:\Users",
            r"\\server\share",
            "Pictures",
        ] {
            assert!(allowed(Path::new(folder)).is_err(), "{folder}");
        }
    }

    #[test]
    fn a_hidden_or_unknown_picture_is_named_only_by_its_mark() {
        assert_eq!(mark("a").len(), 16);
        assert_ne!(mark("a"), mark("b"));
    }
}
