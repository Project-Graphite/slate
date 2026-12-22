use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, ERROR_IO_PENDING, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_OVERLAPPED, ReadFile, WriteFile};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::CreateEventW;
use windows::core::PCWSTR;

pub const HANDSHAKE: u32 = 0;
pub const FRAME: u32 = 1;
pub const CLOSE: u32 = 2;
pub const PING: u32 = 3;
pub const PONG: u32 = 4;
const LARGEST: usize = 4 * 1024 * 1024;
pub const PATIENCE: Duration = Duration::from_secs(6);
const GREETING: Duration = Duration::from_secs(90);

#[derive(Debug, PartialEq)]
pub enum Failure {
    Gone,
    Silent,
    Refused(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Failure::Gone => f.write_str("Discord is not running"),
            Failure::Silent => f.write_str("Discord did not answer"),
            Failure::Refused(why) => write!(f, "Discord refused: {why}"),
        }
    }
}

impl From<Failure> for String {
    fn from(failure: Failure) -> Self {
        failure.to_string()
    }
}

struct Pipe(File);

impl Pipe {
    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }

    fn finish(
        &self,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> io::Result<usize> {
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }?;
        let mut overlapped = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let mut done = 0;
        let result = match start(self.handle(), &mut overlapped) {
            Err(error) if error.code() != ERROR_IO_PENDING.to_hresult() => Err(error),
            _ => unsafe { GetOverlappedResult(self.handle(), &overlapped, &mut done, true) },
        };
        unsafe {
            let _ = CloseHandle(event);
        }
        result?;
        Ok(done as usize)
    }
}

impl Read for &Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.finish(|pipe, overlapped| unsafe {
            ReadFile(pipe, Some(buffer), None, Some(overlapped))
        })
    }
}

impl Write for &Pipe {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.finish(|pipe, overlapped| unsafe {
            WriteFile(pipe, Some(buffer), None, Some(overlapped))
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub fn write_frame(to: &mut impl Write, op: u32, body: &Value) -> io::Result<()> {
    let text = body.to_string();
    let mut frame = Vec::with_capacity(8 + text.len());
    frame.extend_from_slice(&op.to_le_bytes());
    frame.extend_from_slice(&(text.len() as u32).to_le_bytes());
    frame.extend_from_slice(text.as_bytes());
    to.write_all(&frame)
}

pub fn read_frame(from: &mut impl Read) -> io::Result<(u32, Value)> {
    let mut head = [0; 8];
    from.read_exact(&mut head)?;
    let [a, b, c, d, e, f, g, h] = head;
    let length = u32::from_le_bytes([e, f, g, h]) as usize;
    if length > LARGEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    let body = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body)?
    };
    Ok((u32::from_le_bytes([a, b, c, d]), body))
}

type Waiting = Mutex<Option<HashMap<u64, SyncSender<Value>>>>;

struct Line {
    pipe: Pipe,
    writing: Mutex<()>,
    waiting: Waiting,
}

impl Line {
    fn write(&self, op: u32, body: &Value) -> io::Result<()> {
        let _one = self.writing.lock().unwrap();
        write_frame(&mut &self.pipe, op, body)
    }
}

pub struct Rpc {
    line: Arc<Line>,
    reader: Mutex<Option<JoinHandle<()>>>,
    next: AtomicU64,
}

impl Rpc {
    pub fn connect(names: &[String], client: &str) -> Result<(Self, Receiver<Value>), Failure> {
        let pipe = names
            .iter()
            .find_map(|name| {
                OpenOptions::new()
                    .read(true)
                    .write(true)
                    .custom_flags(FILE_FLAG_OVERLAPPED.0)
                    .open(name)
                    .ok()
            })
            .ok_or(Failure::Gone)?;
        let line = Arc::new(Line {
            pipe: Pipe(pipe),
            writing: Mutex::new(()),
            waiting: Mutex::new(Some(HashMap::new())),
        });
        line.write(HANDSHAKE, &json!({"v": 1, "client_id": client}))
            .map_err(|_| Failure::Gone)?;
        let (events, heard) = channel();
        let reading = line.clone();
        let reader = thread::Builder::new()
            .name("discord-pipe".to_owned())
            .stack_size(512 * 1024)
            .spawn(move || {
                while reading.waiting.lock().unwrap().is_some()
                    && let Ok((op, body)) = read_frame(&mut &reading.pipe)
                {
                    match op {
                        FRAME => {
                            let asked = body["nonce"].as_str().and_then(|nonce| {
                                let nonce = nonce.parse().ok()?;
                                reading.waiting.lock().unwrap().as_mut()?.remove(&nonce)
                            });
                            if let Some(asked) = asked {
                                let _ = asked.send(body);
                            } else if body["cmd"] == "DISPATCH" {
                                let _ = events.send(body);
                            }
                        }
                        PING => {
                            let _ = reading.write(PONG, &body);
                        }
                        CLOSE => {
                            let _ = events.send(json!({"cmd": "CLOSE", "data": body}));
                            break;
                        }
                        _ => {}
                    }
                }
                reading.waiting.lock().unwrap().take();
            })
            .expect("the Discord pipe thread starts");
        let rpc = Self {
            line,
            reader: Mutex::new(Some(reader)),
            next: AtomicU64::new(1),
        };
        match heard.recv_timeout(GREETING) {
            Ok(first) if first["evt"] == "READY" => Ok((rpc, heard)),
            Ok(first) => Err(Failure::Refused(
                first["data"]["message"]
                    .as_str()
                    .unwrap_or("the application id was not accepted")
                    .to_owned(),
            )),
            Err(RecvTimeoutError::Timeout) => Err(Failure::Silent),
            Err(RecvTimeoutError::Disconnected) => Err(Failure::Gone),
        }
    }

    pub fn ask(&self, cmd: &str, args: Value) -> Result<Value, Failure> {
        self.send(json!({"cmd": cmd, "args": args}), PATIENCE)
    }

    pub fn subscribe(&self, on: bool, event: &str, args: Value) -> Result<(), Failure> {
        let cmd = if on { "SUBSCRIBE" } else { "UNSUBSCRIBE" };
        self.send(json!({"cmd": cmd, "evt": event, "args": args}), PATIENCE)
            .map(|_| ())
    }

    pub fn send(&self, mut request: Value, patience: Duration) -> Result<Value, Failure> {
        let nonce = self.next.fetch_add(1, Ordering::Relaxed);
        request["nonce"] = nonce.to_string().into();
        let (reply, replied) = sync_channel(1);
        self.line
            .waiting
            .lock()
            .unwrap()
            .as_mut()
            .ok_or(Failure::Gone)?
            .insert(nonce, reply);
        self.line
            .write(FRAME, &request)
            .map_err(|_| Failure::Gone)?;
        let mut reply = replied
            .recv_timeout(patience)
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => Failure::Silent,
                RecvTimeoutError::Disconnected => Failure::Gone,
            })?;
        if reply["evt"] == "ERROR" {
            return Err(Failure::Refused(
                reply["data"]["message"]
                    .as_str()
                    .unwrap_or("no reason given")
                    .to_owned(),
            ));
        }
        Ok(reply["data"].take())
    }

    pub fn close(&self) {
        self.line.waiting.lock().unwrap().take();
        if let Some(reader) = self.reader.lock().unwrap().take() {
            while !reader.is_finished() {
                unsafe {
                    let _ = CancelIoEx(self.line.pipe.handle(), None);
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

impl Drop for Rpc {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::core::HSTRING;

    pub type Heard = Arc<Mutex<Vec<(u32, Value)>>>;

    pub fn discord(answer: impl Fn(&Value) -> Vec<Value> + Send + 'static) -> (Vec<String>, Heard) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            r"\\.\pipe\slate-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let handle = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(name.as_str()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_WAIT,
                1,
                65_536,
                65_536,
                0,
                None,
            )
        };
        assert!(!handle.is_invalid());
        let mut pipe = File::from(unsafe { OwnedHandle::from_raw_handle(handle.0) });
        let heard = Heard::default();
        let kept = heard.clone();
        thread::spawn(move || {
            unsafe {
                let _ = ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None);
            }
            while let Ok((op, body)) = read_frame(&mut pipe) {
                kept.lock().unwrap().push((op, body.clone()));
                let replies = match op {
                    HANDSHAKE => vec![
                        (PING, json!({"beat": 1})),
                        (
                            FRAME,
                            json!({"cmd": "DISPATCH", "evt": "READY", "data": {}}),
                        ),
                    ],
                    FRAME => answer(&body)
                        .into_iter()
                        .map(|reply| (FRAME, reply))
                        .collect(),
                    _ => Vec::new(),
                };
                for (op, reply) in replies {
                    if write_frame(&mut pipe, op, &reply).is_err() {
                        return;
                    }
                }
            }
        });
        (vec![name], heard)
    }

    pub fn reply(request: &Value, data: Value) -> Value {
        json!({"cmd": request["cmd"], "nonce": request["nonce"], "data": data})
    }

    pub fn error(request: &Value, message: &str) -> Value {
        json!({"cmd": request["cmd"], "nonce": request["nonce"], "evt": "ERROR", "data": {"code": 5000, "message": message}})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_greets_answers_pings_and_carries_events() {
        let (pipes, heard) = fake::discord(|request| match request["cmd"].as_str() {
            Some("GET_GUILDS") => vec![
                json!({"cmd": "DISPATCH", "evt": "SPEAKING_START", "data": {"user_id": "1"}}),
                fake::reply(request, json!({"guilds": []})),
            ],
            _ => vec![fake::error(request, "no such command")],
        });
        let (rpc, events) = Rpc::connect(&pipes, "42").unwrap();
        assert_eq!(rpc.ask("GET_GUILDS", json!({})), Ok(json!({"guilds": []})));
        assert_eq!(
            events.recv_timeout(PATIENCE).unwrap()["evt"],
            "SPEAKING_START"
        );
        assert_eq!(
            rpc.ask("NOPE", json!({})),
            Err(Failure::Refused("no such command".to_owned()))
        );
        let heard = heard.lock().unwrap();
        assert_eq!(heard[0], (HANDSHAKE, json!({"v": 1, "client_id": "42"})));
        assert!(heard.contains(&(PONG, json!({"beat": 1}))));
        drop(heard);
        rpc.close();
        assert_eq!(rpc.ask("GET_GUILDS", json!({})), Err(Failure::Gone));
    }

    #[test]
    fn no_discord_is_not_a_refusal() {
        assert_eq!(
            Rpc::connect(&[r"\\.\pipe\slate-test-nobody".to_owned()], "42").err(),
            Some(Failure::Gone)
        );
    }

    #[test]
    fn a_frame_is_an_opcode_a_length_and_json() {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, HANDSHAKE, &json!({"v": 1})).unwrap();
        assert_eq!(bytes[..8], [0, 0, 0, 0, 7, 0, 0, 0]);
        assert_eq!(&bytes[8..], br#"{"v":1}"#);
        write_frame(&mut bytes, PING, &json!(null)).unwrap();
        let mut stream = bytes.as_slice();
        assert_eq!(
            read_frame(&mut stream).unwrap(),
            (HANDSHAKE, json!({"v": 1}))
        );
        assert_eq!(read_frame(&mut stream).unwrap(), (PING, json!(null)));
        assert!(read_frame(&mut stream).is_err());
    }

    #[test]
    fn a_cut_or_oversized_frame_is_refused() {
        assert!(read_frame(&mut [1, 0, 0, 0, 9, 0, 0, 0, b'{'].as_slice()).is_err());
        assert!(read_frame(&mut [1, 0, 0, 0, 255, 255, 255, 255].as_slice()).is_err());
    }
}
