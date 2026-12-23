use super::address::{self, Address};
use serde_json::Value;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::LazyLock;
use std::time::Duration;
use ureq::Agent;
use windows::Win32::Globalization::{MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};

pub const PAGE: u64 = 4 * 1024 * 1024;
pub const PATIENCE: Duration = Duration::from_secs(10);
const HOPS: usize = 5;

pub struct Fetched {
    pub status: u16,
    pub bytes: Vec<u8>,
    pub url: String,
    pub kind: String,
    pub tag: String,
    pub modified: String,
}

impl Fetched {
    pub fn text(&self) -> String {
        decode(&self.bytes, charset(&self.kind))
    }
}

#[derive(Clone, Copy)]
pub enum Reach<'a> {
    Any,
    Near(&'a str),
}

fn public(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(v4) => {
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.octets()[0] == 100 && v4.octets()[1] & 0xc0 == 64)
        }
        IpAddr::V6(v6) => {
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || v6.is_unique_local()
                || v6.is_unicast_link_local())
        }
    }
}

fn allowed(to: &Address, reach: Reach) -> bool {
    match reach {
        Reach::Any => true,
        Reach::Near(home) => {
            to.host.eq_ignore_ascii_case(home)
                || (to.host, to.port)
                    .to_socket_addrs()
                    .is_ok_and(|mut found| found.all(|one| public(one.ip())))
        }
    }
}

pub fn get(
    url: &str,
    headers: &[(&str, &str)],
    limit: u64,
    reach: Reach,
) -> Result<Fetched, String> {
    static SHARED: LazyLock<Agent> = LazyLock::new(|| {
        Agent::config_builder()
            .timeout_global(Some(PATIENCE))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .user_agent("Slate")
            .http_status_as_error(false)
            .build()
            .into()
    });
    let mut url = url.to_owned();
    for _ in 0..HOPS {
        let to = address::split(&url).ok_or("That is not a web address")?;
        let host = to.host.to_owned();
        if !allowed(&to, reach) {
            return Err(format!(
                "{host} is on your own network, so it was not asked"
            ));
        }
        let mut request = SHARED.get(&url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut answer = request
            .call()
            .map_err(|_| format!("{host} did not answer"))?;
        let status = answer.status().as_u16();
        let header = |name: &str| {
            answer
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned()
        };
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            url = address::join(&url, &header("location"))
                .ok_or_else(|| format!("{host} moved to an address Slate cannot open"))?;
            continue;
        }
        let (kind, tag, modified) = (
            header("content-type"),
            header("etag"),
            header("last-modified"),
        );
        match status {
            200..=299 | 304 => {}
            429 => return Err(format!("{host} asks to slow down. Slate tries again later")),
            _ => return Err(format!("{host} answered with {status}")),
        }
        let bytes = answer
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|_| format!("The answer of {host} was too large or broke off"))?;
        return Ok(Fetched {
            status,
            bytes,
            url,
            kind,
            tag,
            modified,
        });
    }
    Err("That address moves too many times".to_owned())
}

pub fn json(url: &str) -> Result<Value, String> {
    let fetched = get(url, &[], PAGE, Reach::Any)?;
    serde_json::from_slice(&fetched.bytes)
        .map_err(|_| "The answer was not what Slate expected".to_owned())
}

fn charset(kind: &str) -> &str {
    kind.split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(name, _)| name.eq_ignore_ascii_case("charset"))
        .map_or("", |(_, value)| value.trim_matches('"'))
}

fn declared(bytes: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]);
    let head = head.strip_prefix("<?xml")?.split("?>").next()?;
    let value = head.split_once("encoding=")?.1;
    let quote = value.chars().next()?;
    Some(value.get(1..)?.split(quote).next()?.to_owned())
}

pub fn decode(bytes: &[u8], charset: &str) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    for (mark, little) in [([0xff, 0xfe], true), ([0xfe, 0xff], false)] {
        if let Some(rest) = bytes.strip_prefix(&mark) {
            let units = rest.as_chunks::<2>().0.iter().map(|pair| {
                if little {
                    u16::from_le_bytes(*pair)
                } else {
                    u16::from_be_bytes(*pair)
                }
            });
            return char::decode_utf16(units)
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect();
        }
    }
    let name = declared(bytes)
        .unwrap_or_else(|| charset.to_owned())
        .to_ascii_lowercase();
    match code_page(&name) {
        Some(page) if !bytes.is_empty() => {
            let mut wide = vec![0; bytes.len()];
            let length = unsafe {
                MultiByteToWideChar(
                    page,
                    MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
                    bytes,
                    Some(&mut wide),
                )
            };
            String::from_utf16_lossy(&wide[..length.max(0) as usize])
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn code_page(name: &str) -> Option<u32> {
    Some(match name {
        "gbk" | "gb2312" | "gb18030" => 54_936,
        "big5" => 950,
        "shift_jis" | "shift-jis" => 932,
        "euc-kr" => 949,
        "koi8-r" => 20_866,
        "koi8-u" => 21_866,
        "iso-8859-1" => 28_591,
        "iso-8859-2" => 28_592,
        "iso-8859-5" => 28_595,
        "iso-8859-7" => 28_597,
        "iso-8859-9" => 28_599,
        "iso-8859-15" => 28_605,
        other => other
            .strip_prefix("windows-")?
            .parse()
            .ok()
            .filter(|page| (874..=1258).contains(page))?,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::thread;

    pub fn serve(replies: Vec<String>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            for reply in replies {
                let (mut socket, _) = listener.accept().unwrap();
                crate::window::http::read(&mut socket).unwrap();
                socket.write_all(reply.as_bytes()).unwrap();
            }
        });
        address
    }

    pub fn reply(status: &str, extra: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
            body.len()
        )
    }

    #[test]
    fn redirects_are_followed_by_hand_and_refusals_are_told_in_words() {
        let server = serve(vec![
            reply("302 Found", "Location: /there\r\n", ""),
            reply("200 OK", "ETag: \"v1\"\r\n", "hello"),
            reply("500 Oops", "", ""),
        ]);
        let found = get(&server, &[], PAGE, Reach::Near("127.0.0.1")).unwrap();
        assert_eq!(
            (found.status, found.bytes.as_slice(), found.tag.as_str()),
            (200, &b"hello"[..], "\"v1\"")
        );
        assert!(found.url.ends_with("/there"));
        let Err(refused) = get(&server, &[], PAGE, Reach::Any) else {
            panic!("500 was accepted");
        };
        assert!(refused.ends_with("answered with 500"));
    }

    #[test]
    fn a_stranger_may_not_lead_into_the_home_network() {
        for inside in [
            "127.0.0.1",
            "192.168.1.1",
            "[::1]",
            "169.254.0.1",
            "[::ffff:10.0.0.1]",
        ] {
            let url = format!("http://{inside}/");
            let Err(why) = get(&url, &[], PAGE, Reach::Near("example.com")) else {
                panic!("{inside} was asked");
            };
            assert!(why.contains("your own network"), "{why}");
        }
    }

    #[test]
    fn old_encodings_become_text() {
        assert_eq!(decode(&[0xd6, 0xd0], "GBK"), "中");
        assert_eq!(
            decode(
                b"<?xml version=\"1.0\" encoding=\"windows-1251\"?>\xcf",
                "utf-8"
            ),
            "<?xml version=\"1.0\" encoding=\"windows-1251\"?>П"
        );
        assert_eq!(decode("é".as_bytes(), ""), "é");
    }
}
