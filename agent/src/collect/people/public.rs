use super::local::short;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;

const COMMUNITY: &str = "https://steamcommunity.com";
const PACE: Duration = Duration::from_millis(1_500);
const ONLINE_KEPT: Duration = Duration::from_secs(120);
const OFFLINE_KEPT: Duration = Duration::from_secs(300);
const LIST_KEPT: Duration = Duration::from_secs(900);
const MANY: usize = 10;
const PATIENCE: Duration = Duration::from_secs(60);
const MOST_PATIENCE: Duration = Duration::from_secs(900);

struct Refusal {
    at: Instant,
    patience: Duration,
    why: &'static str,
}

pub struct Public {
    agent: Agent,
    seen: HashMap<String, (Instant, Value)>,
    listed: Option<Instant>,
    asked: Option<Instant>,
    refused: Option<Refusal>,
}

impl Default for Public {
    fn default() -> Self {
        Self {
            agent: Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(15)))
                .user_agent("Slate")
                .build()
                .into(),
            seen: HashMap::new(),
            listed: None,
            asked: None,
            refused: None,
        }
    }
}

impl Public {
    pub fn next(&mut self, me: &str, friends: &[String]) {
        let mut due = friends
            .iter()
            .filter(|friend| self.wait(friend).is_zero())
            .collect::<Vec<_>>();
        if due.len() > MANY && self.listed.is_none_or(|at| at.elapsed() >= LIST_KEPT) {
            self.listed = Some(Instant::now());
            if let Ok(page) = self.ask(&format!("profiles/{me}/friends")) {
                let now = Instant::now();
                self.seen
                    .extend(listed(&page).map(|(id, player)| (id, (now, player))));
                due.retain(|friend| self.wait(friend).is_zero());
            }
        }
        if let Some(friend) = due
            .iter()
            .min_by_key(|friend| self.seen.get(friend.as_str()).map(|(at, _)| *at))
        {
            self.refresh(friend);
        }
    }

    pub fn refresh(&mut self, id: &str) {
        let Some(account) = short(id).filter(|_| self.wait(id).is_zero() && !self.waits()) else {
            return;
        };
        let found = match self.ask(&format!("miniprofile/{account}")) {
            Ok(page) => shown(id, &page).ok_or("Couldn't read Steam response"),
            Err(ureq::Error::StatusCode(_)) => Err("Steam asked to slow down"),
            Err(_) => Err("Steam did not answer"),
        };
        match found {
            Ok(player) => {
                self.refused = None;
                self.seen.insert(id.to_owned(), (Instant::now(), player));
            }
            Err(why) => {
                let patience = self
                    .refused
                    .as_ref()
                    .map_or(PATIENCE, |last| (last.patience * 2).min(MOST_PATIENCE));
                self.refused = Some(Refusal {
                    at: Instant::now(),
                    patience,
                    why,
                });
            }
        }
    }

    pub fn players(&self, ids: &[String]) -> Vec<Value> {
        ids.iter()
            .filter_map(|id| Some(self.seen.get(id)?.1.clone()))
            .collect()
    }

    pub fn trouble(&self) -> Option<String> {
        self.refused
            .as_ref()
            .filter(|refused| refused.patience > PATIENCE)
            .map(|refused| {
                format!(
                    "{}. Slate will try again in {} min",
                    refused.why,
                    refused
                        .patience
                        .saturating_sub(refused.at.elapsed())
                        .as_secs()
                        .div_ceil(60)
                )
            })
    }

    pub fn rest(&self, friends: &[String]) -> Duration {
        let due = friends
            .iter()
            .map(|friend| self.wait(friend))
            .min()
            .unwrap_or(PATIENCE);
        self.refused
            .as_ref()
            .map_or(due, |refused| {
                due.max(refused.patience.saturating_sub(refused.at.elapsed()))
            })
            .min(PATIENCE)
    }

    fn waits(&self) -> bool {
        self.refused
            .as_ref()
            .is_some_and(|refused| refused.at.elapsed() < refused.patience)
    }

    fn wait(&self, id: &str) -> Duration {
        self.seen.get(id).map_or(Duration::ZERO, |(at, player)| {
            if player["personastate"] == 0 {
                OFFLINE_KEPT
            } else {
                ONLINE_KEPT
            }
            .saturating_sub(at.elapsed())
        })
    }

    fn ask(&mut self, path: &str) -> Result<String, ureq::Error> {
        if let Some(at) = self.asked {
            thread::sleep(PACE.saturating_sub(at.elapsed()));
        }
        self.asked = Some(Instant::now());
        self.agent
            .get(format!("{COMMUNITY}/{path}?l=english"))
            .call()?
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .lossy_utf8(true)
            .read_to_string()
    }
}

fn between<'a>(text: &'a str, before: &str, after: &str) -> Option<&'a str> {
    text.split_once(before)?
        .1
        .split_once(after)
        .map(|(found, _)| found)
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    })
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = rest
            .find(';')
            .filter(|end| *end <= 12)
            .and_then(|end| Some((entity(&rest[1..end])?, end)));
        match found {
            Some((letter, end)) => {
                out.push(letter);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn player(id: &str, state: &str, name: &str, game: Option<&str>, picture: Option<&str>) -> Value {
    let plain = |text: &str| unescape(text.trim());
    json!({
        "steamid": id,
        "personaname": plain(name),
        "personastate": u8::from(state != "offline"),
        "gameextrainfo": game.map(plain),
        "avatarmedium": picture,
    })
}

fn shown(id: &str, page: &str) -> Option<Value> {
    let (state, name) = between(page, "class=\"persona ", "<")?.split_once("\">")?;
    Some(player(
        id,
        state,
        name,
        between(page, "class=\"miniprofile_game_name\">", "<"),
        page.split_once("class=\"playersection_avatar ")
            .and_then(|(_, rest)| between(rest, "src=\"", "\"")),
    ))
}

fn listed(page: &str) -> impl Iterator<Item = (String, Value)> {
    page.split("friend_block_v2 persona ")
        .skip(1)
        .filter_map(|block| {
            let id = between(block, "data-steamid=\"", "\"")?;
            Some((
                id.to_owned(),
                player(
                    id,
                    block.split([' ', '"']).next()?,
                    between(block, "friend_block_content\">", "<")?,
                    between(block, "friend_game_link\">", "<"),
                    between(block, "src=\"", "\""),
                ),
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_profile_tells_the_state_the_game_and_the_picture() {
        let page = r#"<div class="playersection_avatar_frame"><img src="https://shared.akamai.steamstatic.com/frame.png"></div>
            <div class="playersection_avatar border_color_in-game"><img src="https://avatars.akamai.steamstatic.com/a_medium.jpg" srcset="x 1x"></div>
            <span class="persona in-game">Ann &amp; Bo</span><span class="game_state">In-Game</span>
            <span class="miniprofile_game_name">Baldur&#039;s Gate 3</span>"#;
        assert_eq!(
            shown("76561197960287930", page).unwrap(),
            json!({
                "steamid": "76561197960287930",
                "personaname": "Ann & Bo",
                "personastate": 1,
                "gameextrainfo": "Baldur's Gate 3",
                "avatarmedium": "https://avatars.akamai.steamstatic.com/a_medium.jpg",
            })
        );
        let hidden = shown("1", r#"<span class="persona offline">Bo</span>"#).unwrap();
        assert_eq!(hidden["personastate"], 0);
        assert!(hidden["gameextrainfo"].is_null());
        assert!(shown("1", "<div></div>").is_none());
    }

    #[test]
    fn a_public_list_tells_every_friend_at_once() {
        let block = |state: &str, id: &str, name: &str, game: &str| {
            format!(
                "<div class=\"selectable friend_block_v2 persona {state}  \" data-steamid=\"{id}\"><img src=\"https://avatars.x/{id}.jpg\"><div class=\"friend_block_content\">{name}<br><span class=\"friend_small_text\">{game}</span></div></div>"
            )
        };
        let page = format!(
            "<html>{}{}{}",
            block(
                "in-game",
                "1",
                "Ann",
                "<span class=\"friend_game_link\">Chess</span>"
            ),
            block("online", "2", "Bo", ""),
            block("offline", "3", "Cy", "Last Online 3 days ago"),
        );
        let found = listed(&page)
            .map(|(id, player)| {
                (
                    id,
                    player["personastate"].clone(),
                    player["gameextrainfo"].clone(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            [
                ("1".to_owned(), json!(1), json!("Chess")),
                ("2".to_owned(), json!(1), Value::Null),
                ("3".to_owned(), json!(0), Value::Null),
            ]
        );
        assert_eq!(listed("<p>This list is private</p>").count(), 0);
    }

    #[test]
    fn a_friend_is_asked_about_again_only_after_a_while_and_not_while_steam_refuses() {
        let friends = ["76561197960287930", "76561197960287931"].map(str::to_owned);
        let mut public = Public::default();
        assert_eq!(public.rest(&friends), Duration::ZERO);
        for (friend, state) in friends.iter().zip([0, 1]) {
            public.seen.insert(
                friend.clone(),
                (Instant::now(), json!({"personastate": state})),
            );
        }
        assert!(public.wait(&friends[0]) > ONLINE_KEPT);
        assert!(public.wait(&friends[1]) <= ONLINE_KEPT);
        assert_eq!(public.rest(&friends), PATIENCE);
        public.seen.clear();
        public.refused = Some(Refusal {
            at: Instant::now(),
            patience: PATIENCE,
            why: "Steam asked to slow down",
        });
        assert!(public.waits() && public.trouble().is_none());
        assert!(public.rest(&friends) > PATIENCE / 2);
        public.next("76561197960287939", &friends);
        assert!(public.seen.is_empty() && public.asked.is_none());
        public.refused.as_mut().unwrap().patience = PATIENCE * 2;
        assert_eq!(
            public.trouble().unwrap(),
            "Steam asked to slow down. Slate will try again in 2 min"
        );
    }
}
