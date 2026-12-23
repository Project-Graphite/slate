use std::io::{self, Read, Write};

const HEAD: usize = 16 * 1024;
const BODY: usize = 24 * 1024 * 1024;
const GUARDS: &str = "Cache-Control: no-store\r\n\
    Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
    Referrer-Policy: no-referrer\r\n\
    X-Content-Type-Options: nosniff\r\n\
    Cross-Origin-Resource-Policy: same-origin\r\n";

pub struct Request {
    pub method: String,
    pub target: String,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, wanted: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
            .map(|(_, value)| value.as_str())
    }
}

pub fn read(from: &mut impl Read) -> io::Result<Request> {
    read_keeping(from, BODY)
}

pub fn read_keeping(from: &mut impl Read, most: usize) -> io::Result<Request> {
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    let mut more = |bytes: &mut Vec<u8>| -> io::Result<()> {
        let length = from.read(&mut chunk)?;
        if length == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        bytes.extend_from_slice(&chunk[..length]);
        Ok(())
    };
    let end = loop {
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break end;
        }
        if bytes.len() > HEAD {
            return Err(io::Error::other("the request head is too long"));
        }
        more(&mut bytes)?;
    };
    let head = std::str::from_utf8(&bytes[..end]).map_err(io::Error::other)?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target)) = (first.next(), first.next()) else {
        return Err(io::Error::other("this is not a request"));
    };
    let mut request = Request {
        method: method.to_owned(),
        target: target.to_owned(),
        headers: lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.to_owned(), value.trim().to_owned()))
            .collect(),
        body: Vec::new(),
    };
    let length = request
        .header("content-length")
        .map_or(Ok(0), str::parse::<usize>)
        .map_err(io::Error::other)?;
    if length > BODY || request.header("transfer-encoding").is_some() {
        return Err(io::Error::other("the request body is not accepted"));
    }
    let mut body = bytes.split_off(end + 4);
    while body.len() < length.min(most) {
        more(&mut body)?;
    }
    body.truncate(length.min(most));
    request.body = body;
    Ok(request)
}

pub fn respond(
    to: &mut impl Write,
    status: &str,
    kind: &str,
    extra: &str,
    body: &[u8],
) -> io::Result<()> {
    write!(
        to,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n{GUARDS}{extra}\r\n",
        body.len()
    )?;
    to.write_all(body)
}

pub fn stream(to: &mut impl Write) -> io::Result<()> {
    write!(
        to,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n{GUARDS}\r\nretry: 1000\n\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_with_its_body_even_in_pieces() {
        let mut pieces = b"POST /pc HTTP/1.1\r\nHost: a\r\ncontent-LENGTH: 4\r\n"
            .chain(&b"\r\nbo"[..])
            .chain(&b"dyEXTRA"[..]);
        let request = read(&mut pieces).unwrap();
        assert_eq!(
            (request.method.as_str(), request.target.as_str()),
            ("POST", "/pc")
        );
        assert_eq!(request.header("host"), Some("a"));
        assert_eq!(request.body, b"body");
    }

    #[test]
    fn no_more_of_a_body_is_read_than_is_kept() {
        let mut unfinished = &b"POST / HTTP/1.1\r\nContent-Length: 1000000\r\n\r\n0123456789"[..];
        assert_eq!(read_keeping(&mut unfinished, 4).unwrap().body, b"0123");
    }

    #[test]
    fn oversized_and_unfinished_requests_are_refused() {
        let huge = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", BODY + 1);
        assert!(read(&mut huge.as_bytes()).is_err());
        assert!(read(&mut "a".repeat(HEAD * 2).as_bytes()).is_err());
        assert!(read(&mut &b"GET / HTTP/1.1\r\n"[..]).is_err());
    }
}
