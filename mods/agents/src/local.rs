use crate::common::until;
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Pipes::PeekNamedPipe;

const PATIENCE: Duration = Duration::from_secs(5);
const VERSION: u32 = 1;

pub struct App {
    pub name: &'static str,
    home: &'static str,
    hello: &'static str,
}

pub const BEACON: App = App {
    name: "Beacon",
    home: "BEACON_HOME",
    hello: "BCC1",
};

pub const LATTICE: App = App {
    name: "Lattice",
    home: "LATTICE_DATA",
    hello: "LAT1",
};

impl App {
    fn connect(&self) -> io::Result<BufReader<File>> {
        let missing = || io::Error::from(io::ErrorKind::NotFound);
        let home = match std::env::var_os(self.home) {
            Some(home) => PathBuf::from(home),
            None => {
                PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(missing)?).join(self.name)
            }
        };
        let endpoint = fs::read_to_string(home.join("endpoint"))?;
        let mut lines = endpoint.lines().map(str::trim);
        let (Some(name), Some(token)) = (lines.next(), lines.next()) else {
            return Err(missing());
        };
        if !name.starts_with(r"\\.\pipe\") || token.len() != 64 {
            return Err(missing());
        }
        let mut pipe = OpenOptions::new().read(true).write(true).open(name)?;
        if lines
            .next()
            .and_then(|version| version.parse::<u32>().ok())
            .is_some_and(|version| version > VERSION)
        {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "it needs a newer Slate. Update Slate on this PC",
            ));
        }
        pipe.write_all(format!("{}{token}", self.hello).as_bytes())?;
        Ok(BufReader::new(pipe))
    }

    pub fn reach(&self) -> io::Result<()> {
        self.connect().map(drop)
    }

    pub fn ask(&self, request: &Value) -> Result<Value, String> {
        self.ask_within(PATIENCE, request)
    }

    pub fn ask_within(&self, patience: Duration, request: &Value) -> Result<Value, String> {
        let reply = self
            .connect()
            .and_then(|mut pipe| {
                send(&mut pipe, request)?;
                if !until(patience, || arrived(&pipe).unwrap_or(true)) {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                receive(&mut pipe)
            })
            .map_err(|error| format!("{} did not answer: {error}", self.name))?;
        if reply["ok"] == true {
            Ok(reply)
        } else {
            Err(reply["error"]
                .as_str()
                .map_or_else(|| format!("{} refused", self.name), str::to_owned))
        }
    }

    pub fn follow(
        &self,
        wanted: impl Fn() -> bool,
        mut heard: impl FnMut(&Value),
    ) -> io::Result<()> {
        let mut pipe = self.connect()?;
        send(&mut pipe, &json!({"op": "subscribe"}))?;
        let mut latest = Value::Null;
        let mut told = Instant::now();
        while wanted() {
            if arrived(&pipe)? {
                let mut reply = receive(&mut pipe)?;
                if reply["ok"] != true {
                    return Err(io::ErrorKind::ConnectionRefused.into());
                }
                latest = reply["snapshot"].take();
            } else if latest.is_null() || told.elapsed() < Duration::from_secs(1) {
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            heard(&latest);
            told = Instant::now();
        }
        Ok(())
    }
}

fn arrived(pipe: &BufReader<File>) -> io::Result<bool> {
    let mut waiting = 0;
    let handle = HANDLE(pipe.get_ref().as_raw_handle());
    unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut waiting), None) }?;
    Ok(waiting > 0 || !pipe.buffer().is_empty())
}

fn send(pipe: &mut BufReader<File>, request: &Value) -> io::Result<()> {
    pipe.get_mut().write_all(format!("{request}\n").as_bytes())
}

fn receive(pipe: &mut BufReader<File>) -> io::Result<Value> {
    let mut line = String::new();
    if pipe.read_line(&mut line)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(serde_json::from_str(&line)?)
}

#[cfg(test)]
pub mod fake {
    use super::App;
    use serde_json::Value;
    use std::fs::{self, File};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use std::sync::mpsc::{Receiver, channel};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    };
    use windows::core::HSTRING;

    pub const BEACON: App = App {
        name: "Beacon",
        home: "SLATE_FAKE_BEACON",
        hello: "BCC1",
    };

    pub const LATTICE: App = App {
        name: "Lattice",
        home: "SLATE_FAKE_LATTICE",
        hello: "LAT1",
    };

    pub fn serve(
        app: &App,
        mut answer: impl FnMut(&Value) -> Value + Send + 'static,
    ) -> Receiver<Value> {
        let home = std::env::temp_dir().join(format!("{}-{}", app.home, std::process::id()));
        let name = format!(r"\\.\pipe\{}-{}", app.home, std::process::id());
        fs::create_dir_all(&home).unwrap();
        fs::write(
            home.join("endpoint"),
            format!("{name}\n{}\n", "0".repeat(64)),
        )
        .unwrap();
        unsafe { std::env::set_var(app.home, &home) };
        let pipe = move || unsafe {
            let handle = CreateNamedPipeW(
                &HSTRING::from(&name),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE,
                PIPE_UNLIMITED_INSTANCES,
                65_536,
                65_536,
                0,
                None,
            );
            assert!(!handle.is_invalid());
            File::from_raw_handle(handle.0)
        };
        let (seen, requests) = channel();
        let mut next = pipe();
        std::thread::spawn(move || {
            loop {
                let _ = unsafe { ConnectNamedPipe(HANDLE(next.as_raw_handle()), None) };
                let mut reader = BufReader::new(std::mem::replace(&mut next, pipe()));
                let mut preamble = [0; 68];
                let mut line = String::new();
                if reader.read_exact(&mut preamble).is_err() || reader.read_line(&mut line).is_err()
                {
                    continue;
                }
                let request = serde_json::from_str::<Value>(&line).unwrap();
                let reply = format!("{}\n", answer(&request));
                let _ = seen.send(request);
                let _ = reader.get_mut().write_all(reply.as_bytes());
            }
        });
        requests
    }

    pub fn clear(app: &App) {
        fs::remove_dir_all(std::env::var(app.home).unwrap()).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_with_a_newer_connection_asks_for_a_newer_slate() {
        let app = App {
            name: "Newer",
            home: "SLATE_FAKE_NEWER",
            hello: "BCC1",
        };
        fake::serve(&app, |_| json!({"ok": true}));
        let endpoint = PathBuf::from(std::env::var(app.home).unwrap()).join("endpoint");
        let unversioned = fs::read_to_string(&endpoint).unwrap();
        fs::write(&endpoint, format!("{unversioned}{VERSION}\n")).unwrap();
        assert!(app.ask(&json!({"op": "snapshot"})).is_ok());
        fs::write(&endpoint, format!("{unversioned}{}\n", VERSION + 1)).unwrap();
        assert_eq!(
            app.ask(&json!({"op": "snapshot"})).unwrap_err(),
            "Newer did not answer: it needs a newer Slate. Update Slate on this PC"
        );
        fake::clear(&app);
    }

    #[test]
    fn a_silent_app_is_given_up_on() {
        let app = App {
            name: "Silent",
            home: "SLATE_FAKE_SILENT",
            hello: "BCC1",
        };
        fake::serve(&app, |_| {
            thread::sleep(Duration::from_secs(2));
            json!({"ok": true})
        });
        let told = app
            .ask_within(Duration::from_millis(200), &json!({"op": "snapshot"}))
            .unwrap_err();
        assert!(told.starts_with("Silent did not answer"));
        fake::clear(&app);
    }
}
