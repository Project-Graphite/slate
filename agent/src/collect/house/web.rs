use crate::services::Account;
use crate::socket::{Line, Socket};
use crate::tls::{self, Trust};
use serde_json::Value;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;

pub const PATIENCE: Duration = Duration::from_secs(6);
const LARGEST_REPLY: usize = 32 * 1024 * 1024;
const CHANGED: &str =
    "It shows a different certificate than before. If that is expected, remove it and add it again";

#[derive(Clone, Debug, PartialEq)]
pub struct Address {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    pub base: String,
}

impl Address {
    pub fn parse(text: &str, usual_port: u16) -> Result<Self, String> {
        let text = text.trim().trim_end_matches('/');
        let (secure, port, rest) = match text.split_once("://") {
            Some(("http", rest)) => (false, 80, rest),
            Some(("https", rest)) => (true, 443, rest),
            Some(_) => return Err("The address has to start with http or https".to_owned()),
            None => (false, usual_port, text),
        };
        let (place, base) = match rest.find('/') {
            Some(at) => rest.split_at(at),
            None => (rest, ""),
        };
        let invalid = || "That address is not valid".to_owned();
        let (host, port) = if let Some(inside) = place.strip_prefix('[') {
            let (host, after) = inside.split_once(']').ok_or_else(invalid)?;
            match after.strip_prefix(':') {
                Some(given) => (host, given.parse().map_err(|_| invalid())?),
                None => (host, port),
            }
        } else {
            match place.split_once(':') {
                Some((host, given)) if !given.contains(':') => {
                    (host, given.parse().map_err(|_| invalid())?)
                }
                _ => (place, port),
            }
        };
        if host.is_empty() || host.contains(['@', ' ', '?', '#']) {
            return Err(invalid());
        }
        Ok(Self {
            secure,
            host: host.to_owned(),
            port,
            base: base.to_owned(),
        })
    }

    pub fn place(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn url(&self) -> String {
        let scheme = if self.secure { "https" } else { "http" };
        format!("{scheme}://{}{}", self.place(), self.base)
    }
}

pub fn why(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::ConnectionRefused => "Nothing is listening at that address".to_owned(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "It did not answer".to_owned(),
        io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionAborted => {
            "It closed the connection".to_owned()
        }
        _ => format!("It could not be reached: {error}"),
    }
}

pub fn pinned<'a>(saved: Option<&'a str>, place: &str) -> Option<&'a str> {
    let (known, print) = saved?.split_once(' ')?;
    (known == place).then_some(print)
}

pub fn pin(account: &Account, place: &str) -> Option<String> {
    pinned(account.secret("pin").as_deref(), place).map(str::to_owned)
}

pub fn open(account: &Account, address: &Address, given: &str) -> Result<Line, String> {
    let dial = || tls::dial(&address.host, address.port, PATIENCE).map_err(|error| why(&error));
    if !address.secure {
        return Ok(Line::Plain(dial()?));
    }
    let secure = |trust| tls::secure(dial()?, &address.host, trust).map_err(|error| why(&error));
    let line = |made: (tls::Secure, String)| Line::Secure(Box::new(made.0));
    let place = address.place();
    let given = fingerprint(given);
    if !given.is_empty() {
        return secure(Trust::Pinned(given)).map(line);
    }
    if let Some(print) = pin(account, &place) {
        return secure(Trust::Pinned(print)).map(line).map_err(|error| {
            if error.contains("certificate") {
                CHANGED.to_owned()
            } else {
                error
            }
        });
    }
    match secure(Trust::Windows) {
        Ok(made) => Ok(line(made)),
        Err(error) if error.contains("certificate") => {
            first_sight(address)?;
            let made = secure(Trust::Pinned(String::new()))?;
            account.keep_secret("pin", &format!("{place} {}", made.1))?;
            Ok(line(made))
        }
        Err(error) => Err(error),
    }
}

fn first_sight(address: &Address) -> Result<(), String> {
    local_only(address).map_err(|_| "The certificate is not trusted".to_owned())
}

pub fn fingerprint(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_ascii_lowercase()
}

pub fn socket(account: &Account, address: &Address, path: &str) -> Result<Socket, String> {
    Socket::greet(
        open(account, address, "")?,
        &address.place(),
        format!("{}/{path}", address.base).trim_start_matches('/'),
        &[("User-Agent", "Slate")],
    )
    .map_err(|error| why(&error))
}

pub fn send(
    mut line: Line,
    method: &str,
    place: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> io::Result<(u16, Vec<u8>)> {
    let more = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect::<String>();
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {place}\r\nUser-Agent: Slate\r\nConnection: close\r\nContent-Length: {}\r\n{more}\r\n",
        body.len()
    )
    .into_bytes();
    request.extend_from_slice(body);
    line.write_all(&request)?;
    line.flush()?;
    reply(&mut BufReader::new(line))
}

fn reply(pipe: &mut impl BufRead) -> io::Result<(u16, Vec<u8>)> {
    fn line(pipe: &mut impl BufRead) -> io::Result<String> {
        let mut line = String::new();
        if pipe.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(line.trim_end().to_owned())
    }
    let status = line(pipe)?
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or(io::ErrorKind::InvalidData)?;
    let mut length = None;
    let mut chunked = false;
    loop {
        let header = line(pipe)?.to_ascii_lowercase();
        if header.is_empty() {
            break;
        }
        if let Some(value) = header.strip_prefix("content-length:") {
            length = value.trim().parse::<usize>().ok();
        }
        chunked |= header.starts_with("transfer-encoding:") && header.contains("chunked");
    }
    let too_large = || io::Error::new(io::ErrorKind::InvalidData, "The answer is too large");
    let mut body = Vec::new();
    if chunked {
        loop {
            let size = usize::from_str_radix(&line(pipe)?, 16)
                .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
            if size == 0 {
                break;
            }
            let start = body.len();
            if size > LARGEST_REPLY - start {
                return Err(too_large());
            }
            body.resize(start + size, 0);
            pipe.read_exact(&mut body[start..])?;
            line(pipe)?;
        }
    } else if let Some(length) = length {
        if length > LARGEST_REPLY {
            return Err(too_large());
        }
        body.resize(length, 0);
        pipe.read_exact(&mut body)?;
    } else if !matches!(status, 204 | 304) {
        pipe.by_ref()
            .take(LARGEST_REPLY as u64 + 1)
            .read_to_end(&mut body)?;
        if body.len() > LARGEST_REPLY {
            return Err(too_large());
        }
    }
    Ok((status, body))
}

pub fn ask(
    account: &Account,
    address: &Address,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&Value>,
    patience: Duration,
) -> Result<(u16, Vec<u8>), String> {
    let mut headers = headers.to_vec();
    if body.is_some() {
        headers.push(("Content-Type", "application/json"));
    }
    let line = open(account, address, "")?;
    line.wait(patience).map_err(|error| why(&error))?;
    send(
        line,
        method,
        &address.place(),
        &format!("{}{path}", address.base),
        &headers,
        body.map(Value::to_string).unwrap_or_default().as_bytes(),
    )
    .map_err(|error| why(&error))
}

fn near(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(four) => {
            four.is_private()
                || four.is_loopback()
                || four.is_link_local()
                || (four.octets()[0] == 100 && four.octets()[1] & 0xc0 == 64)
        }
        IpAddr::V6(six) => {
            six.is_loopback() || six.is_unique_local() || six.is_unicast_link_local()
        }
    }
}

pub fn local_only(address: &Address) -> Result<(), String> {
    let mut found = (address.host.as_str(), address.port)
        .to_socket_addrs()
        .map_err(|_| "That name was not found on your network".to_owned())?;
    if found.all(|one| near(one.ip())) {
        Ok(())
    } else {
        Err("This address is not on your local network".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_read_as_people_type_them() {
        let read = |text| Address::parse(text, 8123).unwrap();
        assert_eq!(
            read("homeassistant.local").url(),
            "http://homeassistant.local:8123"
        );
        assert_eq!(
            read(" https://home.example/ha/ ").url(),
            "https://home.example:443/ha"
        );
        assert_eq!(read("10.0.0.2:81").place(), "10.0.0.2:81");
        assert_eq!(read("[fd00::2]:81").place(), "[fd00::2]:81");
        assert_eq!(read("fd00::2").port, 8123);
        for bad in ["ftp://x", "", "http://user@host", "host:port"] {
            assert!(Address::parse(bad, 1).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_pin_holds_only_for_the_address_it_was_made_for() {
        assert_eq!(pinned(Some("a:443 ff00"), "a:443"), Some("ff00"));
        assert_eq!(pinned(Some("a:443 ff00"), "b:443"), None);
        assert_eq!(pinned(None, "a:443"), None);
        assert_eq!(fingerprint("AB:cd 01"), "abcd01");
    }

    #[test]
    fn an_unknown_certificate_is_accepted_only_from_the_local_network() {
        let at = |text| Address::parse(text, 443).unwrap();
        assert_eq!(first_sight(&at("https://192.168.1.5")), Ok(()));
        assert_eq!(
            first_sight(&at("https://8.8.8.8")),
            Err("The certificate is not trusted".to_owned())
        );
    }

    #[test]
    fn only_addresses_at_home_count_as_local() {
        for near in [
            "127.0.0.1",
            "192.168.1.5",
            "10.1.1.1",
            "172.20.0.1",
            "100.100.1.1",
        ] {
            assert!(
                local_only(&Address::parse(near, 80).unwrap()).is_ok(),
                "{near}"
            );
        }
        assert!(local_only(&Address::parse("8.8.8.8", 80).unwrap()).is_err());
    }
}
