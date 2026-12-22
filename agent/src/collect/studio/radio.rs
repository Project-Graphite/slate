use serde_json::{Value, json};
use std::io::Read;
use std::time::Duration;
use ureq::Agent;

const DIRECTORIES: [&str; 4] = [
    "https://all.api.radio-browser.info",
    "https://de1.api.radio-browser.info",
    "https://de2.api.radio-browser.info",
    "https://fi1.api.radio-browser.info",
];
const LARGEST_PICTURE: u64 = 256 * 1024;
const LARGEST_GAP: usize = 256 * 1024;

fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .user_agent("Slate")
        .build()
        .into()
}

pub fn web(address: &str) -> bool {
    address.starts_with("http://") || address.starts_with("https://")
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

pub fn search(query: &str) -> Result<Value, String> {
    let path = format!(
        "/json/stations/search?name={}&hidebroken=true&order=clickcount&reverse=true&limit=40",
        encoded(query)
    );
    let mut last = String::new();
    for directory in DIRECTORIES {
        match agent()
            .get(format!("{directory}{path}"))
            .call()
            .and_then(|mut answer| answer.body_mut().read_json::<Value>())
        {
            Ok(found) => return Ok(stations(&found)),
            Err(error) => last = error.to_string(),
        }
    }
    Err(format!("The radio directory did not answer: {last}"))
}

fn stations(found: &Value) -> Value {
    let mut seen = std::collections::BTreeSet::new();
    found
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|station| {
            let text = |key: &str| station[key].as_str().unwrap_or_default().trim();
            let (name, id) = (text("name"), text("stationuuid"));
            let address = Some(text("url_resolved"))
                .filter(|address| web(address))
                .unwrap_or(text("url"));
            (!name.is_empty() && !id.is_empty() && web(address) && seen.insert(address.to_owned()))
                .then(|| {
                    json!({
                        "id": id,
                        "name": name,
                        "address": address,
                        "picture": text("favicon"),
                        "country": text("countrycode"),
                        "codec": text("codec"),
                        "bitrate": station["bitrate"].as_u64(),
                    })
                })
        })
        .collect()
}

pub fn picture(address: &str) -> Result<String, String> {
    if !web(address) {
        return Err("The station has no picture".to_owned());
    }
    let bytes = agent()
        .get(address)
        .call()
        .and_then(|mut answer| {
            answer
                .body_mut()
                .with_config()
                .limit(LARGEST_PICTURE)
                .read_to_vec()
        })
        .map_err(|error| format!("The picture did not come: {error}"))?;
    if bytes.starts_with(b"\x89PNG") || bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Ok(crate::apps::base64(&bytes))
    } else {
        Err("The picture is not a PNG or a JPEG".to_owned())
    }
}

pub fn now_playing(address: &str) -> Option<String> {
    let answer = agent()
        .get(address)
        .header("Icy-MetaData", "1")
        .call()
        .ok()?;
    let gap = answer
        .headers()
        .get("icy-metaint")?
        .to_str()
        .ok()?
        .parse::<usize>()
        .ok()
        .filter(|gap| *gap <= LARGEST_GAP)?;
    title(&mut answer.into_body().into_reader(), gap)
}

fn title(stream: &mut impl Read, gap: usize) -> Option<String> {
    let mut skipped = vec![0; gap + 1];
    stream.read_exact(&mut skipped).ok()?;
    let mut block = vec![0; usize::from(skipped[gap]) * 16];
    stream.read_exact(&mut block).ok()?;
    let text = String::from_utf8_lossy(&block);
    let from = text.split_once("StreamTitle='")?.1;
    let title = from
        .split_once("';")
        .map_or(from, |(title, _)| title)
        .trim();
    (!title.is_empty()).then(|| title.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn only_stations_that_can_play_are_listed_once() {
        let found = json!([
            {"stationuuid": "1", "name": " Jazz ", "url_resolved": "https://a/jazz", "bitrate": 128},
            {"stationuuid": "2", "name": "Copy", "url": "https://a/jazz"},
            {"stationuuid": "3", "name": "File", "url": "file:///c:/x"},
            {"stationuuid": "4", "name": "", "url": "https://a/none"},
        ]);
        let listed = stations(&found);
        assert_eq!(listed.as_array().unwrap().len(), 1);
        assert_eq!(listed[0]["name"], "Jazz");
        assert_eq!(encoded("rock & roll"), "rock%20%26%20roll");
    }

    #[test]
    fn the_title_of_the_song_is_read_from_the_stream() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut head = [0; 1024];
            let _ = stream.read(&mut head).unwrap();
            let mut body =
                b"HTTP/1.1 200 OK\r\nicy-metaint: 4\r\nConnection: close\r\n\r\nabcd\x02".to_vec();
            let mut block = b"StreamTitle='A song';".to_vec();
            block.resize(32, 0);
            body.extend(block);
            stream.write_all(&body).unwrap();
        });
        assert_eq!(now_playing(&address).as_deref(), Some("A song"));
    }
}
