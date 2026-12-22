use crate::collect::media::Media;
use crate::hub::Hub;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use ureq::Agent;

const LRCLIB: &str = "https://lrclib.net/api";
const REMEMBERED: usize = 100;

pub struct Song {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub seconds: i64,
}

pub fn run(hub: &Hub, media: &Media) -> ! {
    crate::collect::audio::prepare();
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent("Slate")
        .build()
        .into();
    let mut known = HashMap::<String, Value>::new();
    let mut quiet = Instant::now();
    hub.collect("lyrics", Duration::from_secs(1), move || {
        let Some(song) = media.song().filter(|song| !song.title.is_empty()) else {
            return Some(Value::Null);
        };
        if let Some(found) = known.get(&song.key) {
            return Some(found.clone());
        }
        let failed = json!({"song": song.key, "status": "error"});
        if Instant::now() < quiet {
            return Some(failed);
        }
        match look_up(&agent, &song) {
            Ok(found) => {
                if known.len() >= REMEMBERED {
                    known.clear();
                }
                known.insert(song.key, found.clone());
                Some(found)
            }
            Err(error) => {
                crate::log::write(&format!("lyrics: {error}"));
                quiet = Instant::now() + Duration::from_secs(60);
                Some(failed)
            }
        }
    })
}

fn fetch(agent: &Agent, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    match agent
        .get(format!("{LRCLIB}/{path}"))
        .query_pairs(query.iter().copied())
        .call()
    {
        Ok(mut reply) => reply
            .body_mut()
            .read_to_string()
            .map_err(|error| error.to_string())
            .and_then(|body| serde_json::from_str(&body).map_err(|error| error.to_string())),
        Err(ureq::Error::StatusCode(404)) => Ok(Value::Null),
        Err(error) => Err(error.to_string()),
    }
}

fn look_up(agent: &Agent, song: &Song) -> Result<Value, String> {
    let seconds = song.seconds.to_string();
    if !song.album.is_empty() && song.seconds > 0 {
        let exact = fetch(
            agent,
            "get",
            &[
                ("track_name", &song.title),
                ("artist_name", &song.artist),
                ("album_name", &song.album),
                ("duration", &seconds),
            ],
        )?;
        if exact["syncedLyrics"].is_string() || exact["instrumental"] == true {
            return Ok(shape(&song.key, &exact));
        }
    }
    let mut asked = queries(&song.title, &song.artist);
    asked.dedup();
    let mut words = Value::Null;
    for (title, artist) in asked {
        let found = fetch(
            agent,
            "search",
            &[("track_name", &title), ("artist_name", &artist)],
        )?;
        if let Some(entry) = best(&found, song.seconds) {
            return Ok(shape(&song.key, entry));
        }
        if words.is_null() {
            words = untimed(&found, song.seconds);
        }
    }
    Ok(shape(&song.key, &words))
}

fn queries(title: &str, artist: &str) -> Vec<(String, String)> {
    let named = title
        .strip_prefix(artist)
        .and_then(|rest| rest.strip_prefix(" - "))
        .unwrap_or(title);
    let bare = [" (", " [", " - "]
        .iter()
        .filter_map(|mark| named.find(mark))
        .min()
        .map_or(named, |end| &named[..end]);
    let first = artist
        .split([',', '&', ';', '/'])
        .next()
        .unwrap_or(artist)
        .trim();
    vec![
        (named.to_owned(), artist.to_owned()),
        (bare.to_owned(), first.to_owned()),
    ]
}

fn off(entry: &Value, seconds: i64) -> i64 {
    (entry["duration"].as_f64().unwrap_or_default() - seconds as f64).abs() as i64
}

fn untimed(found: &Value, seconds: i64) -> Value {
    let closest = found
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["plainLyrics"].is_string())
        .min_by_key(|entry| off(entry, seconds));
    json!({"plainLyrics": closest.map(|entry| &entry["plainLyrics"])})
}

fn best(found: &Value, seconds: i64) -> Option<&Value> {
    found
        .as_array()?
        .iter()
        .filter(|entry| {
            entry["syncedLyrics"].is_string()
                || entry["plainLyrics"].is_string()
                || entry["instrumental"] == true
        })
        .filter(|entry| seconds <= 0 || off(entry, seconds) <= 5)
        .min_by_key(|entry| (!entry["syncedLyrics"].is_string(), off(entry, seconds)))
}

fn shape(song: &str, entry: &Value) -> Value {
    let synced = entry["syncedLyrics"]
        .as_str()
        .map(timed)
        .unwrap_or_default();
    let (status, timed, lines) = if !synced.is_empty() {
        ("ok", true, synced)
    } else if let Some(plain) = entry["plainLyrics"].as_str() {
        let lines = plain.lines().map(|text| json!({"text": text})).collect();
        ("ok", false, lines)
    } else if entry["instrumental"] == true {
        ("instrumental", false, Vec::new())
    } else {
        ("none", false, Vec::new())
    };
    json!({"song": song, "status": status, "synced": timed, "lines": lines})
}

fn timed(text: &str) -> Vec<Value> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        let mut starts = Vec::new();
        while let Some((stamp, after)) =
            rest.strip_prefix('[').and_then(|rest| rest.split_once(']'))
        {
            let Some((minutes, seconds)) = stamp.split_once(':') else {
                break;
            };
            let (Ok(minutes), Ok(seconds)) = (minutes.parse::<u64>(), seconds.parse::<f64>())
            else {
                break;
            };
            starts.push(minutes * 60_000 + (seconds * 1_000.).round() as u64);
            rest = after;
        }
        lines.extend(starts.into_iter().map(|at| (at, rest.trim())));
    }
    lines.sort_by_key(|(at, _)| *at);
    lines
        .into_iter()
        .map(|(at, text)| json!({"at": at, "text": text}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timed_lines_are_read_in_order_and_tags_are_left_out() {
        let lines = timed("[ar:Someone]\n[00:12.50] Second\n[00:01.00][01:00.00] Chorus");
        assert_eq!(
            lines,
            [
                json!({"at": 1_000, "text": "Chorus"}),
                json!({"at": 12_500, "text": "Second"}),
                json!({"at": 60_000, "text": "Chorus"}),
            ]
        );
    }

    #[test]
    fn timed_lyrics_of_the_closest_length_win() {
        let found = json!([
            {"duration": 200, "plainLyrics": "a"},
            {"duration": 203, "syncedLyrics": "[00:01.00] b"},
            {"duration": 260, "syncedLyrics": "[00:01.00] c"},
        ]);
        assert_eq!(best(&found, 200).unwrap()["duration"], 203);
        assert_eq!(shape("k", &Value::Null)["status"], "none");
    }

    #[test]
    fn another_length_of_the_song_gives_its_words_without_times() {
        let found = json!([
            {"duration": 94, "plainLyrics": "a", "syncedLyrics": "[00:01.00] a"},
            {"duration": 249, "plainLyrics": "b", "syncedLyrics": "[00:01.00] b"},
        ]);
        assert!(best(&found, 240).is_none());
        let shaped = shape("k", &untimed(&found, 240));
        assert_eq!(shaped["synced"], false);
        assert_eq!(shaped["lines"], json!([{"text": "b"}]));
        assert_eq!(shape("k", &untimed(&json!([]), 240))["status"], "none");
    }

    #[test]
    fn extras_are_dropped_on_the_second_search() {
        assert_eq!(
            queries("Band - Song (Live) - Remastered", "Band")[1],
            ("Song".to_owned(), "Band".to_owned())
        );
        assert_eq!(queries("Song", "One, Two")[1].1, "One");
    }
}
