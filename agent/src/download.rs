use crate::server::hex;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::thread;
use std::time::Duration;

const PIECE: u64 = 8 * 1024 * 1024;
const TRIES: u32 = 10;

pub struct Wanted<'a> {
    pub name: &'a str,
    pub address: &'a str,
    pub sha256: &'a str,
    pub size: u64,
}

fn piece(wanted: &Wanted, from: u64) -> Result<Vec<u8>, String> {
    let to = (from + PIECE).min(wanted.size) - 1;
    ureq::get(wanted.address)
        .config()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .header("User-Agent", "Slate")
        .header("Range", format!("bytes={from}-{to}"))
        .call()
        .and_then(|mut answer| answer.body_mut().with_config().limit(PIECE).read_to_vec())
        .map_err(|_| {
            format!(
                "{} could not be downloaded. Check the internet connection",
                wanted.name
            )
        })
}

pub fn digest(path: &Path) -> io::Result<String> {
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

pub fn download(wanted: &Wanted, place: &Path, told: impl Fn(u64)) -> Result<(), String> {
    let unsaved = |error: io::Error| format!("{} was not saved: {error}", wanted.name);
    let draft = place.with_added_extension("part");
    if let Some(folder) = place.parent() {
        fs::create_dir_all(folder).map_err(unsaved)?;
    }
    let mut file = File::options()
        .create(true)
        .append(true)
        .open(&draft)
        .map_err(unsaved)?;
    let mut done = file.metadata().map_err(unsaved)?.len();
    let mut tries = 0;
    while done < wanted.size {
        told(done);
        match piece(wanted, done) {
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
    if !digest(&draft)
        .map_err(unsaved)?
        .eq_ignore_ascii_case(wanted.sha256)
    {
        fs::remove_file(&draft).map_err(unsaved)?;
        return Err(format!(
            "{} did not arrive as it was published. Download it again",
            wanted.name
        ));
    }
    fs::rename(&draft, place).map_err(unsaved)
}
