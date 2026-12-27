use crate::apps::base64;
use crate::registry::Registry;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ureq::Agent;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, IWICBitmapSource,
    IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapTransformRotate90, WICBitmapTransformRotate180,
    WICBitmapTransformRotate270, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Pictures, KF_FLAG_DEFAULT, SHCreateMemStream, SHGetKnownFolderPath,
};
use windows::core::{GUID, Result, w};

const WIDE: u32 = 1920;
const MARK: u32 = 192;
const LARGEST_SIDE: u32 = 2048;
const LARGEST: u64 = 40 * 1024 * 1024;
const LISTED: usize = 200;

pub fn register(registry: &mut Registry) {
    registry.family("look", &[], act);
}

pub fn act(message: &Value) -> std::result::Result<Value, String> {
    let text = |key: &str| {
        message[key]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| format!("Fill in the {key}"))
    };
    match message["act"].as_str().unwrap_or_default() {
        "look.pictures" => Ok(list(&pictures()?)),
        "look.picture" => read(&pictures()?, Path::new(text("path")?))
            .and_then(|bytes| shown(&bytes, WIDE, false)),
        "look.web" => fetch(&address(text("url")?)?).and_then(|bytes| shown(&bytes, WIDE, false)),
        "look.icon" => icon(&address(text("url")?)?),
        "look.cover" => {
            let url = text("url")?;
            if !from_spotify(url) {
                return Err("Only covers from Spotify are loaded".to_owned());
            }
            fetch(url).map(|bytes| base64(&bytes).into())
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

pub fn pictures() -> std::result::Result<PathBuf, String> {
    unsafe {
        let found = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None)
            .map_err(|error| format!("The Pictures folder was not found: {}", error.message()))?;
        let path = found.to_string().map(PathBuf::from);
        CoTaskMemFree(Some(found.0.cast()));
        path.map_err(|_| "The Pictures folder was not found".to_owned())
    }
}

fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            [
                "jpg", "jpeg", "png", "bmp", "gif", "webp", "heic", "tif", "tiff",
            ]
            .contains(&extension.to_ascii_lowercase().as_str())
        })
}

fn list(folder: &Path) -> Value {
    let mut found = Vec::new();
    let mut waiting = vec![folder.to_owned()];
    while let Some(next) = waiting.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => waiting.push(path),
                Ok(kind) if kind.is_file() && is_picture(&path) => {
                    let changed = entry.metadata().and_then(|about| about.modified()).ok();
                    found.push((changed, path));
                }
                _ => {}
            }
        }
    }
    found.sort_by_key(|one| std::cmp::Reverse(one.0));
    found
        .into_iter()
        .take(LISTED)
        .map(|(_, path)| {
            let name = path.strip_prefix(folder).unwrap_or(&path);
            json!({"name": name.to_string_lossy(), "path": path.to_string_lossy()})
        })
        .collect()
}

fn read(folder: &Path, path: &Path) -> std::result::Result<Vec<u8>, String> {
    let gone = |_| "That picture is no longer there".to_owned();
    let path = path.canonicalize().map_err(gone)?;
    if !path.starts_with(folder.canonicalize().map_err(gone)?) || !is_picture(&path) {
        return Err("Only pictures in the Pictures folder can be used".to_owned());
    }
    if fs::metadata(&path).map_err(gone)?.len() > LARGEST {
        return Err("That picture is too large".to_owned());
    }
    fs::read(path).map_err(gone)
}

fn address(url: &str) -> std::result::Result<String, String> {
    match url.split_once("://") {
        None => Ok(format!("https://{url}")),
        Some(("http" | "https", _)) => Ok(url.to_owned()),
        Some(_) => Err("Use a web address".to_owned()),
    }
}

fn from_spotify(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(host, _)| {
            [".scdn.co", ".spotifycdn.com"]
                .iter()
                .any(|end| host.ends_with(end))
                && host
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-.".contains(&byte))
        })
}

fn fetch(url: &str) -> std::result::Result<Vec<u8>, String> {
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(6)))
        .user_agent("Slate")
        .build()
        .into();
    agent
        .get(url)
        .call()
        .and_then(|mut answer| answer.body_mut().with_config().limit(LARGEST).read_to_vec())
        .map_err(|error| format!("The address did not answer: {error}"))
}

fn origin(url: &str) -> &str {
    let host = url.find("://").map_or(0, |at| at + 3);
    url[host..]
        .find(['/', '?', '#'])
        .map_or(url, |at| &url[..host + at])
}

fn linked(page: &str, url: &str) -> Vec<String> {
    let mut found: Vec<(bool, String)> = page
        .split('<')
        .filter(|tag| tag.to_ascii_lowercase().starts_with("link "))
        .filter_map(|tag| {
            let tag = tag.split('>').next()?;
            let value = |name: &str| {
                let at = tag.to_ascii_lowercase().find(&format!("{name}="))? + name.len() + 1;
                let quote = tag[at..]
                    .chars()
                    .next()
                    .filter(|c| matches!(c, '"' | '\''))?;
                tag[at + 1..].split(quote).next()
            };
            let rel = value("rel")?.to_ascii_lowercase();
            let href = value("href")?;
            rel.contains("icon").then(|| {
                let full = if href.contains("://") {
                    href.to_owned()
                } else if let Some(rest) = href.strip_prefix("//") {
                    format!("https://{rest}")
                } else {
                    format!("{}/{}", origin(url), href.trim_start_matches('/'))
                };
                (rel.contains("apple"), full)
            })
        })
        .collect();
    found.sort_by_key(|(apple, _)| !apple);
    found.into_iter().map(|(_, href)| href).collect()
}

fn icon(url: &str) -> std::result::Result<Value, String> {
    let page = fetch(url)?;
    linked(&String::from_utf8_lossy(&page), url)
        .into_iter()
        .chain([
            format!("{}/apple-touch-icon.png", origin(url)),
            format!("{}/favicon.ico", origin(url)),
        ])
        .find_map(|candidate| {
            fetch(&candidate)
                .and_then(|bytes| shown(&bytes, MARK, true))
                .ok()
        })
        .ok_or_else(|| "That site has no icon Slate can use".to_owned())
}

pub fn stored(bytes: &[u8]) -> std::result::Result<Vec<u8>, String> {
    crate::collect::audio::prepare();
    let format = if bytes.starts_with(b"\x89PNG") {
        GUID_ContainerFormatPng
    } else {
        GUID_ContainerFormatJpeg
    };
    resized(bytes, LARGEST_SIDE, &format).map_err(|_| "That is not a picture".to_owned())
}

fn shown(bytes: &[u8], widest: u32, clear: bool) -> std::result::Result<Value, String> {
    crate::collect::audio::prepare();
    let format = if clear {
        GUID_ContainerFormatPng
    } else {
        GUID_ContainerFormatJpeg
    };
    resized(bytes, widest, &format)
        .map(|bytes| base64(&bytes).into())
        .map_err(|_| "That is not a picture".to_owned())
}

fn resized(bytes: &[u8], widest: u32, format: &GUID) -> Result<Vec<u8>> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
        let from: IStream =
            SHCreateMemStream(Some(bytes)).ok_or_else(windows::core::Error::from_thread)?;
        let frame = factory
            .CreateDecoderFromStream(&from, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let turned = frame.GetMetadataQueryReader().and_then(|about| {
            let mut found = PROPVARIANT::default();
            about.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut found)?;
            u16::try_from(&found)
        });
        let share = (f64::from(widest) / f64::from(width.max(height).max(1))).min(1.0);
        let scaled = |side: u32| ((f64::from(side) * share).round() as u32).max(1);
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(
            &frame,
            scaled(width),
            scaled(height),
            WICBitmapInterpolationModeFant,
        )?;
        let to: IStream = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let encoder = factory.CreateEncoder(format, std::ptr::null())?;
        encoder.Initialize(&to, WICBitmapEncoderNoCache)?;
        let mut written = None;
        encoder.CreateNewFrame(&mut written, std::ptr::null_mut())?;
        let written = written.ok_or_else(windows::core::Error::from_thread)?;
        written.Initialize(None)?;
        let upright = match turned {
            Ok(3) => Some(WICBitmapTransformRotate180),
            Ok(6) => Some(WICBitmapTransformRotate90),
            Ok(8) => Some(WICBitmapTransformRotate270),
            _ => None,
        };
        let picture: IWICBitmapSource = match upright {
            Some(turn) => {
                let held = factory.CreateBitmapFromSource(&scaler, WICBitmapCacheOnLoad)?;
                let rotator = factory.CreateBitmapFlipRotator()?;
                rotator.Initialize(&held, turn)?;
                rotator.into()
            }
            None => scaler.into(),
        };
        written.WriteSource(&picture, std::ptr::null())?;
        written.Commit()?;
        encoder.Commit()?;
        let mut about = STATSTG::default();
        to.Stat(&mut about, STATFLAG_NONAME)?;
        let mut bytes = vec![0; about.cbSize as usize];
        to.Seek(0, STREAM_SEEK_SET, None)?;
        let mut read = 0;
        to.Read(
            bytes.as_mut_ptr().cast(),
            bytes.len() as u32,
            Some(&mut read),
        )
        .ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_inside_the_folder_are_read() {
        let base = std::env::temp_dir().join(format!("slate-looks-{}", std::process::id()));
        let inside = base.join("pictures");
        fs::create_dir_all(&inside).unwrap();
        fs::write(inside.join("a.png"), b"picture").unwrap();
        fs::write(inside.join("notes.txt"), b"words").unwrap();
        fs::write(base.join("outside.png"), b"picture").unwrap();
        assert_eq!(read(&inside, &inside.join("a.png")).unwrap(), b"picture");
        assert!(read(&inside, &inside.join("notes.txt")).is_err());
        assert!(read(&inside, &inside.join("..").join("outside.png")).is_err());
        assert_eq!(list(&inside)[0]["name"], "a.png");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_photo_lying_on_its_side_is_stood_up() {
        crate::collect::audio::prepare();
        let mut bitmap = b"BM".to_vec();
        bitmap.extend([86u32, 0, 54, 40, 4, 2].map(u32::to_le_bytes).concat());
        bitmap.extend([1, 0, 32, 0]);
        bitmap.extend([0; 24]);
        bitmap.extend([200; 32]);
        let mut photo = resized(&bitmap, 100, &GUID_ContainerFormatJpeg).unwrap();
        photo.splice(
            2..2,
            *b"\xff\xe1\0\x22Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0",
        );
        let shown = resized(&photo, 100, &GUID_ContainerFormatPng).unwrap();
        assert_eq!(shown[16..24], [0, 0, 0, 2, 0, 0, 0, 4]);
    }

    #[test]
    fn a_cover_comes_from_spotify_and_nowhere_else() {
        for url in [
            "https://i.scdn.co/image/ab67",
            "https://mosaic.scdn.co/300/ab67",
            "https://image-cdn-ak.spotifycdn.com/image/ab67",
        ] {
            assert!(from_spotify(url), "{url}");
        }
        for url in [
            "http://i.scdn.co/image/ab67",
            "https://192.168.1.1/x.scdn.co",
            "https://192.168.1.1?.scdn.co/",
            "https://192.168.1.1#.scdn.co/",
            "https://192.168.1.1:80\\.scdn.co/",
            "https://scdn.co.test/image",
            "https://name@i.scdn.co/image",
            "spotify:image:ab67",
        ] {
            assert!(!from_spotify(url), "{url}");
            assert!(act(&json!({"act": "look.cover", "url": url})).is_err());
        }
    }

    #[test]
    fn a_page_names_its_icons_and_the_large_one_comes_first() {
        let page = r#"<head><link rel="icon" href="/small.png"><LINK rel='apple-touch-icon' href="//cdn.test/big.png"></head>"#;
        assert_eq!(
            linked(page, "https://site.test/a/b"),
            ["https://cdn.test/big.png", "https://site.test/small.png"]
        );
        assert!(address("file:///c:/secret").is_err());
        assert_eq!(address("site.test").unwrap(), "https://site.test");
    }
}
