use crate::tls::{self, Secure, Trust};
use ring::rand::{SecureRandom, SystemRandom};
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const LARGEST: usize = 16 * 1024 * 1024;

pub enum Line {
    Plain(TcpStream),
    Secure(Box<Secure>),
}

impl Line {
    pub fn wait(&self, patience: Duration) -> io::Result<()> {
        match self {
            Self::Plain(stream) => stream,
            Self::Secure(stream) => &stream.sock,
        }
        .set_read_timeout(Some(patience))
    }
}

impl Read for Line {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buffer),
            Self::Secure(stream) => stream.read(buffer),
        }
    }
}

impl Write for Line {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(buffer),
            Self::Secure(stream) => stream.write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            Self::Secure(stream) => stream.flush(),
        }
    }
}

pub struct Socket {
    line: Line,
    buffer: Vec<u8>,
    message: Vec<u8>,
}

impl Socket {
    pub fn open(url: &str, headers: &[(&str, &str)], patience: Duration) -> io::Result<Self> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "That address is not valid");
        let (scheme, rest) = url.split_once("://").ok_or_else(invalid)?;
        let private = matches!(scheme, "wss" | "https");
        let (place, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (host, port) = match place.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().map_err(|_| invalid())?),
            None => (place, if private { 443 } else { 80 }),
        };
        let stream = tls::dial(host, port, patience)?;
        let line = if private {
            Line::Secure(Box::new(tls::secure(stream, host, Trust::Windows)?.0))
        } else {
            Line::Plain(stream)
        };
        Self::greet(line, place, path, headers)
    }

    pub fn greet(
        mut line: Line,
        place: &str,
        path: &str,
        headers: &[(&str, &str)],
    ) -> io::Result<Self> {
        let more = headers
            .iter()
            .map(|(name, value)| format!("{name}: {value}\r\n"))
            .collect::<String>();
        line.write_all(
            format!("GET /{path} HTTP/1.1\r\nHost: {place}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: c2xhdGUgc2xhdGUgc2xhdA==\r\nSec-WebSocket-Version: 13\r\n{more}\r\n")
                .as_bytes(),
        )?;
        line.flush()?;
        let mut buffer = Vec::new();
        let head = loop {
            if let Some(at) = buffer.windows(4).position(|four| four == b"\r\n\r\n") {
                break at;
            }
            if buffer.len() > 16 * 1024 || take(&mut line, &mut buffer)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        };
        let status = String::from_utf8_lossy(&buffer[..head])
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned();
        if !status.contains(" 101") {
            return Err(io::Error::other(format!("It answered “{status}”")));
        }
        buffer.drain(..head + 4);
        Ok(Self {
            line,
            buffer,
            message: Vec::new(),
        })
    }

    pub fn send(&mut self, text: &str) -> io::Result<()> {
        self.write(1, text.as_bytes())
    }

    pub fn send_bytes(&mut self, body: &[u8]) -> io::Result<()> {
        self.write(2, body)
    }

    fn write(&mut self, kind: u8, body: &[u8]) -> io::Result<()> {
        let mut mask = [0; 4];
        SystemRandom::new()
            .fill(&mut mask)
            .map_err(|_| io::Error::other("no random bytes"))?;
        let mut frame = vec![0x80 | kind];
        match body.len() {
            short @ 0..=125 => frame.push(0x80 | short as u8),
            medium @ 126..=65_535 => {
                frame.push(0x80 | 126);
                frame.extend((medium as u16).to_be_bytes());
            }
            long => {
                frame.push(0x80 | 127);
                frame.extend((long as u64).to_be_bytes());
            }
        }
        frame.extend(mask);
        frame.extend(
            body.iter()
                .zip(mask.iter().cycle())
                .map(|(byte, mask)| byte ^ mask),
        );
        self.line.write_all(&frame)?;
        self.line.flush()
    }

    pub fn receive(&mut self, patience: Duration) -> io::Result<Option<String>> {
        Ok(self
            .receive_bytes(patience)?
            .map(|message| String::from_utf8_lossy(&message).into_owned()))
    }

    pub fn receive_bytes(&mut self, patience: Duration) -> io::Result<Option<Vec<u8>>> {
        self.line.wait(patience.max(Duration::from_millis(1)))?;
        loop {
            while let Some((kind, last, body)) = self.frame()? {
                match kind {
                    8 => return Err(io::ErrorKind::ConnectionAborted.into()),
                    9 => self.write(10, &body)?,
                    10 => {}
                    _ => {
                        self.message.extend(body);
                        if self.message.len() > LARGEST {
                            return Err(io::Error::other("The message is too long"));
                        }
                        if last {
                            return Ok(Some(std::mem::take(&mut self.message)));
                        }
                    }
                }
            }
            match take(&mut self.line, &mut self.buffer) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(_) => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn frame(&mut self) -> io::Result<Option<(u8, bool, Vec<u8>)>> {
        let [first, second, ..] = self.buffer[..] else {
            return Ok(None);
        };
        let (start, length) = match second & 0x7f {
            126 => (4, self.number(2)),
            127 => (10, self.number(8)),
            short => (2, Some(short.into())),
        };
        let Some(length) = length else {
            return Ok(None);
        };
        if length > LARGEST {
            return Err(io::Error::other("The message is too long"));
        }
        if self.buffer.len() < start + length {
            return Ok(None);
        }
        let body = self.buffer[start..start + length].to_vec();
        self.buffer.drain(..start + length);
        Ok(Some((first & 0x0f, first & 0x80 != 0, body)))
    }

    fn number(&self, bytes: usize) -> Option<usize> {
        Some(
            self.buffer
                .get(2..2 + bytes)?
                .iter()
                .fold(0usize, |sum, byte| sum.wrapping_shl(8) | usize::from(*byte)),
        )
    }
}

fn take(line: &mut Line, buffer: &mut Vec<u8>) -> io::Result<usize> {
    let mut part = [0; 8192];
    let read = line.read(&mut part)?;
    buffer.extend_from_slice(&part[..read]);
    Ok(read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn messages_arrive_whole_however_they_are_cut_up() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut head = [0; 1024];
            let read = stream.read(&mut head).unwrap();
            assert!(String::from_utf8_lossy(&head[..read]).starts_with("GET /live HTTP/1.1"));
            stream
                .write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n\x01\x03one")
                .unwrap();
            thread::sleep(Duration::from_millis(30));
            stream.write_all(b"\x89\x01!\x80\x04 two").unwrap();
            let long = "x".repeat(70_000);
            stream.write_all(b"\x81\x7f").unwrap();
            stream
                .write_all(&(long.len() as u64).to_be_bytes())
                .unwrap();
            stream.write_all(long.as_bytes()).unwrap();
            let mut pong = [0; 7];
            stream.read_exact(&mut pong).unwrap();
            assert_eq!((pong[0], pong[6] ^ pong[2]), (0x8a, b'!'));
            let mut said = [0; 8];
            stream.read_exact(&mut said).unwrap();
            assert_eq!(
                (said[0], said[6] ^ said[2], said[7] ^ said[3]),
                (0x81, b'h', b'i')
            );
        });
        let wait = Duration::from_secs(3);
        let mut socket = Socket::open(&format!("ws://{address}/live"), &[], wait).unwrap();
        assert_eq!(socket.receive(wait).unwrap().unwrap(), "one two");
        assert_eq!(socket.receive(wait).unwrap().unwrap().len(), 70_000);
        socket.send("hi").unwrap();
        server.join().unwrap();
        assert!(socket.receive(wait).is_err());
    }
}
