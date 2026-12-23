use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::Agent;
use ureq::http::{HeaderMap, Request};

pub struct Api {
    name: &'static str,
    agent: Agent,
    blocked: Mutex<u64>,
}

#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }
}

pub enum Body<'a> {
    None,
    Json(&'a Value),
    Form(&'a [(&'a str, &'a str)]),
}

impl Api {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            agent: Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(20)))
                .http_status_as_error(false)
                .user_agent("Slate")
                .build()
                .into(),
            blocked: Mutex::new(0),
        }
    }

    pub fn send(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Body,
    ) -> Result<Reply, String> {
        let name = self.name;
        let wait = self.blocked.lock().unwrap().saturating_sub(now());
        if wait > 0 {
            return Err(self.limited(wait));
        }
        let mut request = Request::builder().method(method).uri(url);
        for (key, value) in headers {
            request = request.header(*key, *value);
        }
        let text = match body {
            Body::None => None,
            Body::Json(value) => {
                request = request.header("Content-Type", "application/json; charset=utf-8");
                Some(value.to_string())
            }
            Body::Form(pairs) => {
                request = request.header("Content-Type", "application/x-www-form-urlencoded");
                Some(query(pairs))
            }
        };
        let unbuilt = |_| format!("The {name} address does not look right");
        let unanswered = |error: ureq::Error| format!("{name} did not answer: {}", plain(&error));
        let mut response = match text {
            None if method == "GET" || method == "DELETE" => {
                self.agent.run(request.body(()).map_err(unbuilt)?)
            }
            text => self
                .agent
                .run(request.body(text.unwrap_or_default()).map_err(unbuilt)?),
        }
        .map_err(unanswered)?;
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let text = response
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .lossy_utf8(true)
            .read_to_string()
            .map_err(unanswered)?;
        let reply = Reply {
            status,
            headers,
            body: serde_json::from_str(&text).unwrap_or(Value::String(text)),
        };
        let retry = reply
            .header("retry-after")
            .and_then(|value| value.parse::<u64>().ok());
        if let Some(wait) = retry.filter(|_| matches!(status, 403 | 429)) {
            *self.blocked.lock().unwrap() = now() + wait;
            return Err(self.limited(wait));
        }
        match status {
            401 => Err(format!(
                "{name} did not accept the sign-in. Check it in Slate on the PC"
            )),
            429 => Err(self.limited(60)),
            _ => Ok(reply),
        }
    }

    pub fn expect(&self, reply: Reply) -> Result<Value, String> {
        if (200..300).contains(&reply.status) {
            return Ok(reply.body);
        }
        let name = self.name;
        let why = reply.body["message"]
            .as_str()
            .or_else(|| reply.body.as_str().filter(|text| text.len() < 120))
            .filter(|why| !why.is_empty());
        Err(match why {
            Some(why) => format!("{name} refused: {why}"),
            None => format!("{name} refused with code {}", reply.status),
        })
    }

    fn limited(&self, seconds: u64) -> String {
        format!(
            "{} asked to slow down. Try again in {} min",
            self.name,
            seconds.div_ceil(60).max(1)
        )
    }
}

fn plain(error: &ureq::Error) -> String {
    match error {
        ureq::Error::Timeout(_) => "it took too long".to_owned(),
        ureq::Error::HostNotFound => "that address was not found".to_owned(),
        ureq::Error::Io(error) => error.kind().to_string(),
        _ => "the connection failed".to_owned(),
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

pub fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

pub fn query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{key}={}", encoded(value)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn words<'a>(message: &'a Value, key: &str) -> Result<&'a str, String> {
    message[key]
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| format!("{key} is needed"))
}

#[cfg(test)]
pub mod fake {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    pub type Heard = Arc<Mutex<Vec<String>>>;

    pub fn server(replies: Vec<(u16, &str, String)>) -> (String, Heard) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Heard::default();
        let seen = asked.clone();
        let replies = replies
            .into_iter()
            .map(|(status, headers, body)| {
                format!(
                    "HTTP/1.1 {status} X\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            })
            .collect::<Vec<_>>();
        std::thread::spawn(move || {
            for reply in replies {
                let (mut socket, _) = listener.accept().unwrap();
                let mut got = Vec::new();
                let mut piece = [0; 4096];
                loop {
                    let length = socket.read(&mut piece).unwrap();
                    got.extend_from_slice(&piece[..length]);
                    let text = String::from_utf8_lossy(&got).into_owned();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let wanted = head
                        .to_ascii_lowercase()
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length: ")?.parse().ok())
                        .unwrap_or(0usize);
                    if body.len() >= wanted || length == 0 {
                        seen.lock().unwrap().push(text);
                        break;
                    }
                }
                socket.write_all(reply.as_bytes()).unwrap();
            }
        });
        (address, asked)
    }
}
