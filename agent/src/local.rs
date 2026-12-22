use crate::hub::Hub;
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::Duration;

pub struct App {
    name: &'static str,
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
        pipe.write_all(format!("{}{token}", self.hello).as_bytes())?;
        Ok(BufReader::new(pipe))
    }

    pub fn running(&self) -> bool {
        self.connect().is_ok()
    }

    pub fn ask(&self, request: &Value) -> Result<(), String> {
        let reply = self
            .connect()
            .and_then(|mut pipe| {
                send(&mut pipe, request)?;
                receive(&mut pipe)
            })
            .map_err(|error| format!("{} did not answer: {error}", self.name))?;
        if reply["ok"] == true {
            Ok(())
        } else {
            Err(reply["error"]
                .as_str()
                .map_or_else(|| format!("{} refused", self.name), str::to_owned))
        }
    }

    pub fn run(&self, hub: &Hub, topic: &'static str, reduce: fn(&Value) -> Value) -> ! {
        loop {
            hub.wait_watched(topic);
            if self.follow(hub, topic, reduce).is_err() {
                hub.publish(topic, &json!({"running": false}));
                hub.rest(topic, Duration::from_secs(10));
            }
        }
    }

    fn follow(
        &self,
        hub: &Hub,
        topic: &'static str,
        reduce: fn(&Value) -> Value,
    ) -> io::Result<()> {
        let mut pipe = self.connect()?;
        send(&mut pipe, &json!({"op": "subscribe"}))?;
        while hub.watched(topic) {
            let reply = receive(&mut pipe)?;
            if reply["ok"] != true {
                return Err(io::ErrorKind::ConnectionRefused.into());
            }
            hub.publish(topic, &reduce(&reply["snapshot"]));
        }
        Ok(())
    }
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
