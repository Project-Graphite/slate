use crate::apps::base64;
use crate::server::random;
use crate::wait::until;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(300);
const FREED: Duration = Duration::from_secs(2);

static TURN: AtomicU64 = AtomicU64::new(0);

pub struct Consent {
    listener: TcpListener,
    turn: u64,
    pub state: String,
}

pub fn abandon() {
    TURN.fetch_add(1, Ordering::SeqCst);
}

pub fn url_safe(bytes: &[u8]) -> String {
    base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

pub fn secret() -> Result<String, String> {
    random::<32>()
        .map(|bytes| url_safe(&bytes))
        .map_err(|error| error.to_string())
}

impl Consent {
    pub fn on(port: u16) -> Result<Self, String> {
        let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
        let mut bound = Err("Slate could not wait for the sign-in".to_owned());
        until(FREED, || {
            bound = TcpListener::bind(("127.0.0.1", port))
                .map_err(|error| format!("Slate could not wait for the sign-in: {error}"));
            bound.is_ok()
        });
        let listener = bound?;
        let unready = |error: std::io::Error| error.to_string();
        listener.set_nonblocking(true).map_err(unready)?;
        Ok(Self {
            turn,
            state: secret()?,
            listener,
        })
    }

    pub fn code(self) -> Result<String, String> {
        let end = Instant::now() + PATIENCE;
        while Instant::now() < end && TURN.load(Ordering::SeqCst) == self.turn {
            let Ok((mut socket, _)) = self.listener.accept() else {
                thread::sleep(Duration::from_millis(200));
                continue;
            };
            let mut request = [0; 4096];
            let read = socket
                .set_nonblocking(false)
                .and_then(|()| socket.set_read_timeout(Some(Duration::from_secs(2))))
                .and_then(|()| socket.read(&mut request))
                .unwrap_or(0);
            let found = answered(&String::from_utf8_lossy(&request[..read]), &self.state);
            let say = if found.is_some() {
                "You can close this page and go back to Slate."
            } else {
                "Slate did not get a sign-in here."
            };
            let _ = write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{say}",
                say.len()
            );
            if let Some(code) = found {
                return Ok(code);
            }
        }
        Err("Nobody signed in on the page that opened. Try again".to_owned())
    }
}

fn answered(request: &str, state: &str) -> Option<String> {
    let query = request.split_whitespace().nth(1)?.split_once('?')?.1;
    let value = |name: &str| {
        query
            .split('&')
            .find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
    };
    (value("state")? == state).then(|| value("code").map(str::to_owned))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    #[test]
    fn only_the_sign_in_slate_started_is_taken() {
        assert_eq!(
            answered("GET /spotify?code=abc&state=s1 HTTP/1.1", "s1").unwrap(),
            "abc"
        );
        assert!(answered("GET /spotify?code=abc&state=other HTTP/1.1", "s1").is_none());
        assert!(answered("GET /favicon.ico HTTP/1.1", "s1").is_none());
    }

    #[test]
    fn a_sign_in_is_waited_for_and_a_second_one_ends_the_first() {
        let first = Consent::on(0).unwrap();
        let port = first.listener.local_addr().unwrap().port();
        let waiting = thread::spawn(move || first.code());
        let second = Consent::on(port).unwrap();
        assert!(waiting.join().unwrap().is_err());
        let state = second.state.clone();
        let waiting = thread::spawn(move || second.code());
        for path in [
            "/favicon.ico".to_owned(),
            format!("/?code=abc&state={state}"),
        ] {
            let mut page = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(page, "GET {path} HTTP/1.1\r\n\r\n").unwrap();
            page.read_to_string(&mut String::new()).unwrap();
        }
        assert_eq!(waiting.join().unwrap().unwrap(), "abc");
    }
}
