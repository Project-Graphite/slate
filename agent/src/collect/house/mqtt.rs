use super::web;
use crate::socket::{Line, Socket};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

const LARGEST: usize = 2 * 1024 * 1024;
const ACKNOWLEDGE: Duration = Duration::from_secs(6);

pub enum Wire {
    Stream(Box<Line>),
    Socket(Box<Socket>),
}

impl Wire {
    fn write(&mut self, packet: &[u8]) -> io::Result<()> {
        match self {
            Self::Stream(line) => {
                line.write_all(packet)?;
                line.flush()
            }
            Self::Socket(socket) => socket.send_bytes(packet),
        }
    }

    fn read(&mut self, buffer: &mut Vec<u8>, patience: Duration) -> io::Result<bool> {
        let patience = patience.max(Duration::from_millis(1));
        match self {
            Self::Stream(line) => {
                line.wait(patience)?;
                let mut part = [0; 8192];
                match line.read(&mut part) {
                    Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
                    Ok(read) => {
                        buffer.extend_from_slice(&part[..read]);
                        Ok(true)
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) =>
                    {
                        Ok(false)
                    }
                    Err(error) => Err(error),
                }
            }
            Self::Socket(socket) => Ok(match socket.receive_bytes(patience)? {
                Some(part) => {
                    buffer.extend(part);
                    true
                }
                None => false,
            }),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Publication {
    pub topic: String,
    pub payload: Vec<u8>,
    pub qos: u8,
    pub retain: bool,
}

pub struct Options {
    pub client: String,
    pub user: String,
    pub password: Option<String>,
    pub keep_alive: u16,
    pub clean: bool,
    pub will: Option<Publication>,
}

fn field(body: &mut Vec<u8>, value: &[u8]) {
    body.extend((value.len().min(0xffff) as u16).to_be_bytes());
    body.extend(&value[..value.len().min(0xffff)]);
}

fn packet(head: u8, body: &[u8]) -> Vec<u8> {
    let mut packet = vec![head];
    let mut length = body.len();
    loop {
        let more = length > 127;
        packet.push((length % 128) as u8 | if more { 128 } else { 0 });
        length /= 128;
        if !more {
            break;
        }
    }
    packet.extend(body);
    packet
}

fn take(buffer: &mut Vec<u8>) -> Result<Option<(u8, Vec<u8>)>, String> {
    let mut length = 0;
    for at in 1..=4 {
        let Some(&byte) = buffer.get(at) else {
            return Ok(None);
        };
        length |= usize::from(byte & 127) << (7 * (at - 1));
        if byte & 128 == 0 {
            if length > LARGEST {
                break;
            }
            if buffer.len() <= at + length {
                return Ok(None);
            }
            let head = buffer[0];
            let body = buffer[at + 1..=at + length].to_vec();
            buffer.drain(..=at + length);
            return Ok(Some((head, body)));
        }
    }
    Err("The broker sent a message that is too long".to_owned())
}

fn publication(head: u8, body: &[u8]) -> Option<(Publication, Option<u16>)> {
    let qos = head >> 1 & 3;
    let length = usize::from(u16::from_be_bytes([*body.first()?, *body.get(1)?]));
    let topic = String::from_utf8_lossy(body.get(2..2 + length)?).into_owned();
    let mut rest = body.get(2 + length..)?;
    let id = if qos > 0 {
        let id = u16::from_be_bytes([*rest.first()?, *rest.get(1)?]);
        rest = &rest[2..];
        Some(id)
    } else {
        None
    };
    Some((
        Publication {
            topic,
            payload: rest.to_vec(),
            qos,
            retain: head & 1 != 0,
        },
        id,
    ))
}

pub fn matches(filter: &str, topic: &str) -> bool {
    if topic.starts_with('$') && !filter.starts_with('$') {
        return false;
    }
    let mut parts = topic.split('/');
    for wanted in filter.split('/') {
        match wanted {
            "#" => return true,
            "+" => {
                if parts.next().is_none() {
                    return false;
                }
            }
            exact => {
                if parts.next() != Some(exact) {
                    return false;
                }
            }
        }
    }
    parts.next().is_none()
}

pub struct Client {
    wire: Wire,
    buffer: Vec<u8>,
    arrived: VecDeque<Publication>,
    keep_alive: Duration,
    sent: Instant,
    pinged: Option<Instant>,
    packet: u16,
}

impl Client {
    pub fn connect(wire: Wire, options: &Options) -> Result<Self, String> {
        let mut flags = if options.clean { 2 } else { 0 };
        let mut body = Vec::new();
        field(&mut body, options.client.as_bytes());
        if let Some(will) = &options.will {
            flags |= 4 | (will.qos.min(1) << 3) | if will.retain { 32 } else { 0 };
            field(&mut body, will.topic.as_bytes());
            field(&mut body, &will.payload);
        }
        if !options.user.is_empty() {
            flags |= 128;
            field(&mut body, options.user.as_bytes());
            if let Some(password) = &options.password {
                flags |= 64;
                field(&mut body, password.as_bytes());
            }
        }
        let mut head = Vec::new();
        field(&mut head, b"MQTT");
        head.push(4);
        head.push(flags);
        head.extend(options.keep_alive.to_be_bytes());
        head.extend(body);
        let mut client = Self {
            wire,
            buffer: Vec::new(),
            arrived: VecDeque::new(),
            keep_alive: Duration::from_secs(options.keep_alive.max(5).into()),
            sent: Instant::now(),
            pinged: None,
            packet: 0,
        };
        client.write(&packet(0x10, &head))?;
        let answer = client.await_packet(0x20)?;
        match answer.get(1) {
            Some(0) => Ok(client),
            Some(4 | 5) => Err("The broker refused the user name or password".to_owned()),
            Some(2) => Err("The broker refused this client ID".to_owned()),
            _ => Err("The broker refused the connection".to_owned()),
        }
    }

    fn write(&mut self, packet: &[u8]) -> Result<(), String> {
        self.sent = Instant::now();
        self.wire.write(packet).map_err(|error| web::why(&error))
    }

    fn next_packet(&mut self, patience: Duration) -> Result<Option<(u8, Vec<u8>)>, String> {
        let end = Instant::now() + patience;
        loop {
            if let Some(found) = take(&mut self.buffer)? {
                return Ok(Some(found));
            }
            let left = end.saturating_duration_since(Instant::now());
            if !self
                .wire
                .read(&mut self.buffer, left)
                .map_err(|error| web::why(&error))?
                && Instant::now() >= end
            {
                return Ok(None);
            }
        }
    }

    fn handle(&mut self, head: u8, body: &[u8]) -> Result<(), String> {
        match head >> 4 {
            3 => {
                if let Some((message, id)) = publication(head, body) {
                    if let Some(id) = id {
                        self.write(&packet(0x40, &id.to_be_bytes()))?;
                    }
                    self.arrived.push_back(message);
                }
            }
            13 => self.pinged = None,
            _ => {}
        }
        Ok(())
    }

    fn await_packet(&mut self, kind: u8) -> Result<Vec<u8>, String> {
        let end = Instant::now() + ACKNOWLEDGE;
        loop {
            let (head, body) = self
                .next_packet(end.saturating_duration_since(Instant::now()))?
                .ok_or("The broker did not answer")?;
            if head & 0xf0 == kind {
                return Ok(body);
            }
            self.handle(head, &body)?;
        }
    }

    fn number(&mut self) -> u16 {
        self.packet = self.packet.checked_add(1).unwrap_or(1);
        self.packet
    }

    pub fn subscribe(&mut self, topics: &[String]) -> Result<(), String> {
        if topics.is_empty() {
            return Ok(());
        }
        let mut body = self.number().to_be_bytes().to_vec();
        for topic in topics {
            field(&mut body, topic.as_bytes());
            body.push(0);
        }
        self.write(&packet(0x82, &body))?;
        let granted = self.await_packet(0x90)?;
        match granted.iter().skip(2).filter(|code| **code >= 128).count() {
            0 => Ok(()),
            refused => Err(format!("The broker refused {refused} of the topics")),
        }
    }

    pub fn publish(&mut self, message: &Publication) -> Result<(), String> {
        let qos = message.qos.min(1);
        let mut body = Vec::new();
        field(&mut body, message.topic.as_bytes());
        if qos > 0 {
            body.extend(self.number().to_be_bytes());
        }
        body.extend(&message.payload);
        self.write(&packet(0x30 | qos << 1 | u8::from(message.retain), &body))?;
        if qos > 0 {
            self.await_packet(0x40)?;
        }
        Ok(())
    }

    pub fn receive(&mut self, patience: Duration) -> Result<Option<Publication>, String> {
        if let Some(message) = self.arrived.pop_front() {
            return Ok(Some(message));
        }
        if self
            .pinged
            .is_some_and(|since| since.elapsed() > self.keep_alive)
        {
            return Err("The broker stopped answering".to_owned());
        }
        if self.pinged.is_none() && self.sent.elapsed() >= self.keep_alive * 3 / 4 {
            self.write(&packet(0xc0, &[]))?;
            self.pinged = Some(Instant::now());
        }
        if let Some((head, body)) = self.next_packet(patience)? {
            self.handle(head, &body)?;
        }
        Ok(self.arrived.pop_front())
    }

    pub fn disconnect(mut self) -> Result<(), String> {
        self.write(&packet(0xe0, &[]))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    pub fn read_packet(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> (u8, Vec<u8>) {
        loop {
            if let Some(found) = take(buffer).unwrap() {
                return found;
            }
            let mut part = [0; 1024];
            let read = stream.read(&mut part).unwrap();
            assert!(read > 0, "the client hung up");
            buffer.extend_from_slice(&part[..read]);
        }
    }

    pub fn dial(port: u16) -> Wire {
        Wire::Stream(Box::new(Line::Plain(
            TcpStream::connect(("127.0.0.1", port)).unwrap(),
        )))
    }

    #[test]
    fn a_session_signs_in_subscribes_and_publishes_as_mqtt_3_1_1() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let broker = thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut buffer = Vec::new();
            let (head, hello) = read_packet(&mut stream, &mut buffer);
            assert_eq!(head, 0x10);
            assert_eq!(&hello[..7], &[0, 4, b'M', b'Q', b'T', b'T', 4]);
            assert_eq!(hello[7], 128 | 64 | 8 | 4 | 2);
            assert_eq!(&hello[8..10], &30u16.to_be_bytes());
            assert!(hello.ends_with(b"\0\x04user\0\x06secret"));
            stream.write_all(&[0x20, 2, 0, 0]).unwrap();
            let (head, wanted) = read_packet(&mut stream, &mut buffer);
            assert_eq!((head, &wanted[2..]), (0x82, &b"\0\x03a/+\0"[..]));
            stream
                .write_all(&[0x90, 3, wanted[0], wanted[1], 0])
                .unwrap();
            stream.write_all(b"\x33\x09\0\x03a/b\0\x07on").unwrap();
            let (head, ack) = read_packet(&mut stream, &mut buffer);
            assert_eq!((head, ack), (0x40, vec![0, 7]));
            let (head, sent) = read_packet(&mut stream, &mut buffer);
            assert_eq!(head, 0x33);
            assert_eq!(&sent[..5], b"\0\x03c/d");
            assert!(sent.ends_with(b"off"));
            stream.write_all(&[0x40, 2, sent[5], sent[6]]).unwrap();
            assert_eq!(read_packet(&mut stream, &mut buffer).0, 0xe0);
        });
        let mut client = Client::connect(
            dial(port),
            &Options {
                client: "slate-test".to_owned(),
                user: "user".to_owned(),
                password: Some("secret".to_owned()),
                keep_alive: 30,
                clean: true,
                will: Some(Publication {
                    topic: "gone".to_owned(),
                    payload: b"bye".to_vec(),
                    qos: 1,
                    retain: false,
                }),
            },
        )
        .unwrap();
        client.subscribe(&["a/+".to_owned()]).unwrap();
        let got = client.receive(Duration::from_secs(3)).unwrap().unwrap();
        assert_eq!(
            (got.topic.as_str(), got.payload.as_slice(), got.retain),
            ("a/b", &b"on"[..], true)
        );
        client
            .publish(&Publication {
                topic: "c/d".to_owned(),
                payload: b"off".to_vec(),
                qos: 1,
                retain: true,
            })
            .unwrap();
        client.disconnect().unwrap();
        broker.join().unwrap();
    }

    #[test]
    fn wildcards_match_as_brokers_match_them() {
        assert!(matches("home/+/temp", "home/hall/temp"));
        assert!(matches("sensors/#", "sensors/a/b"));
        assert!(matches("#", "a"));
        assert!(!matches("#", "$SYS/uptime"));
        assert!(!matches("home/+", "home/a/b"));
        assert!(!matches("home/a", "home"));
    }

    #[test]
    fn long_bodies_carry_their_length_in_several_bytes() {
        let mut buffer = packet(0x30, &vec![7; 20_000]);
        assert_eq!(buffer[1..4], [0xa0, 0x9c, 0x01]);
        buffer.truncate(100);
        assert!(take(&mut buffer).unwrap().is_none());
        assert!(take(&mut vec![0x30, 0xff, 0xff, 0xff, 0x7f]).is_err());
    }
}
