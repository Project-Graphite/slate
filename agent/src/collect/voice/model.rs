use super::engine::Engine;
use crate::config::Config;
use crate::server::hex;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

macro_rules! shipped {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("../../../assets/speech/", $name)).as_slice())),*]
    };
}

const ENGINE_FILES: [(&str, &[u8]); 15] = shipped![
    "transcribe.dll",
    "ggml.dll",
    "ggml-base.dll",
    "ggml-cpu-x64.dll",
    "ggml-cpu-sse42.dll",
    "ggml-cpu-sandybridge.dll",
    "ggml-cpu-haswell.dll",
    "ggml-cpu-skylakex.dll",
    "ggml-cpu-cannonlake.dll",
    "ggml-cpu-cascadelake.dll",
    "ggml-cpu-icelake.dll",
    "ggml-cpu-alderlake.dll",
    "msvcp140.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
];
const ENGINE_VERSION: &str = "engine-0.6.0";
const MODEL: &str = "cohere-transcribe-2.0-nano-Q8_0.gguf";
const FROM: &str = "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11";
const SHA256: &str = "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89";
const SIZE: u64 = 527_797_280;
const PIECE: u64 = 8 * 1024 * 1024;
const TRIES: u32 = 10;

struct Fetching {
    done: Option<u64>,
    failed: Option<String>,
}

static FETCHING: Mutex<Fetching> = Mutex::new(Fetching {
    done: None,
    failed: None,
});
static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

pub fn folder(slate: &Path) -> PathBuf {
    slate.join("voice")
}

pub fn here(config: &Config) -> bool {
    fs::metadata(folder(config.folder()).join(MODEL)).is_ok_and(|file| file.len() == SIZE)
}

pub fn state(config: &Config) -> Value {
    let fetching = FETCHING.lock().unwrap();
    json!({
        "ready": here(config),
        "size": SIZE,
        "done": fetching.done,
        "failed": fetching.failed,
    })
}

pub fn fetch(config: &Config) {
    let mut fetching = FETCHING.lock().unwrap();
    if fetching.done.is_some() || here(config) {
        return;
    }
    (fetching.done, fetching.failed) = (Some(0), None);
    let folder = folder(config.folder());
    thread::spawn(move || {
        let failed = download(&folder).err();
        if let Some(why) = &failed {
            crate::log::write(&format!("voice: {why}"));
        }
        *FETCHING.lock().unwrap() = Fetching { done: None, failed };
    });
}

fn download(folder: &Path) -> Result<(), String> {
    let unsaved = |error: io::Error| format!("The speech model was not saved: {error}");
    let draft = folder.join(format!("{MODEL}.part"));
    fs::create_dir_all(folder).map_err(unsaved)?;
    let mut file = File::options()
        .create(true)
        .append(true)
        .open(&draft)
        .map_err(unsaved)?;
    let mut done = file.metadata().map_err(unsaved)?.len();
    let mut tries = 0;
    while done < SIZE {
        FETCHING.lock().unwrap().done = Some(done);
        match piece(done) {
            Ok(bytes) => {
                file.write_all(&bytes).map_err(unsaved)?;
                done += bytes.len() as u64;
                tries = 0;
            }
            Err(why) if tries == TRIES => return Err(why),
            Err(_) => {
                tries += 1;
                thread::sleep(Duration::from_secs(3));
            }
        }
    }
    file.sync_all().map_err(unsaved)?;
    drop(file);
    if digest(&draft).map_err(unsaved)? != SHA256 {
        fs::remove_file(&draft).map_err(unsaved)?;
        return Err(
            "The speech model did not arrive as it was published. Download it again".into(),
        );
    }
    fs::rename(&draft, folder.join(MODEL)).map_err(unsaved)
}

fn piece(from: u64) -> Result<Vec<u8>, String> {
    let to = (from + PIECE).min(SIZE) - 1;
    ureq::get(format!("{FROM}/{MODEL}"))
        .config()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .header("User-Agent", "Slate")
        .header("Range", format!("bytes={from}-{to}"))
        .call()
        .and_then(|mut answer| answer.body_mut().with_config().limit(PIECE).read_to_vec())
        .map_err(|_| {
            "The speech model could not be downloaded. Check the internet connection".to_owned()
        })
}

fn digest(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut all = ring::digest::Context::new(&ring::digest::SHA256);
    let mut part = vec![0; 1024 * 1024];
    loop {
        match file.read(&mut part)? {
            0 => return Ok(hex(all.finish().as_ref())),
            length => all.update(&part[..length]),
        }
    }
}

fn unpacked(folder: &Path) -> io::Result<PathBuf> {
    let folder = folder.join(ENGINE_VERSION);
    fs::create_dir_all(&folder)?;
    for (name, bytes) in ENGINE_FILES {
        let place = folder.join(name);
        if fs::metadata(&place).map_or(0, |file| file.len()) != bytes.len() as u64 {
            fs::write(place, bytes)?;
        }
    }
    Ok(folder.join(ENGINE_FILES[0].0))
}

pub fn hear(config: &Config, sound: &[f32]) -> Result<String, String> {
    let mut engine = ENGINE.lock().unwrap();
    let engine = match engine.as_mut() {
        Some(engine) => engine,
        None => {
            let folder = folder(config.folder());
            let library = unpacked(&folder)
                .map_err(|error| format!("The speech engine was not unpacked: {error}"))?;
            engine.insert(Engine::load(&library, &folder.join(MODEL))?)
        }
    };
    engine.hear(sound)
}

pub fn rest() {
    *ENGINE.lock().unwrap() = None;
}
