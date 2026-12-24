use crate::collect::routines;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const LIMIT: u64 = 2_000_000_000;

fn files(folder: &Path) -> io::Result<Vec<(PathBuf, u64)>> {
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut files = fs::read_dir(folder)?
        .map(|entry| {
            let entry = entry?;
            Ok((entry.path(), entry.metadata()?.len()))
        })
        .collect::<io::Result<Vec<_>>>()?;
    files.sort();
    Ok(files)
}

pub fn size(folder: &Path) -> Option<u64> {
    Some(files(folder).ok()?.iter().map(|(_, size)| size).sum())
}

fn trim(folder: &Path, limit: u64) -> io::Result<()> {
    let files = files(folder)?;
    let mut size = files.iter().map(|(_, size)| size).sum::<u64>();
    for (path, length) in files {
        if size <= limit {
            break;
        }
        fs::remove_file(path)?;
        size -= length;
    }
    Ok(())
}

fn append(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join(name))?
        .write_all(bytes)?;
    trim(folder, LIMIT)
}

pub fn add(folder: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    append(folder, &format!("{}-{name}", routines::clock().day), bytes)
        .map_err(|error| format!("What the sensors read was not kept: {error}"))
}

pub fn forget(folder: &Path) -> Result<(), String> {
    if !folder.exists() {
        return Ok(());
    }
    fs::remove_dir_all(folder).map_err(|error| format!("The record was not deleted: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_days_go_first_when_the_record_is_full() {
        let folder = std::env::temp_dir().join(format!("slate-record-{}", std::process::id()));
        assert_eq!(size(&folder), Some(0));
        for name in ["20261224-a", "20261225-a", "20261224-pc", "20261226-a"] {
            append(&folder, name, &[7; 60]).unwrap();
            append(&folder, name, &[7; 40]).unwrap();
        }
        assert_eq!(size(&folder), Some(400));
        trim(&folder, 250).unwrap();
        let left = files(&folder).unwrap();
        assert_eq!(
            left.iter()
                .map(|(path, _)| path.file_name().unwrap().to_str().unwrap())
                .collect::<Vec<_>>(),
            ["20261225-a", "20261226-a"]
        );
        forget(&folder).unwrap();
        assert_eq!(size(&folder), Some(0));
        forget(&folder).unwrap();
    }
}
