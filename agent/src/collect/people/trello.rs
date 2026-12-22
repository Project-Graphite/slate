use super::rest::{Api, Body, query, words};
use super::when;
use crate::config::Config;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

const TRELLO: &str = "https://api.trello.com/1";
const CARDS: usize = 100;

pub static SERVICE: Service = Service {
    id: "trello",
    name: "Trello",
    about: "Your cards by due date",
    group: "Work and people",
    help: "At trello.com/power-ups/admin make a Power-Up of your own, open API key, then use the Token link next to the key. Paste both here. The token can change your cards, so keep it to yourself.",
    page: "https://trello.com/power-ups/admin",
    many: false,
    fields: &[
        Field {
            key: "key",
            title: "API key",
            ask: Ask::Secret(""),
            needed: true,
        },
        Field {
            key: "token",
            title: "Token",
            ask: Ask::Secret(""),
            needed: true,
        },
    ],
    topics: &["trello"],
    check: |account| {
        let me = Client::of(account)?.get("members/me?fields=fullName")?;
        Ok(format!(
            "Signed in as {}",
            me["fullName"].as_str().unwrap_or("you")
        ))
    },
};

struct Client {
    api: Api,
    base: String,
    key: String,
    token: String,
}

fn id<'a>(message: &'a Value, key: &str) -> Result<&'a str, String> {
    Some(words(message, key)?)
        .filter(|id| id.len() == 24 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| format!("{key} does not look right"))
}

impl Client {
    fn of(account: &Account) -> Result<Self, String> {
        let secret = |key: &str| {
            account
                .secret(key)
                .filter(|value| {
                    value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
                .ok_or("The Trello key or token does not look right")
        };
        Ok(Self {
            api: Api::new("Trello"),
            base: TRELLO.to_owned(),
            key: secret("key")?,
            token: secret("token")?,
        })
    }

    fn send(&self, method: &str, path: &str) -> Result<Value, String> {
        let signed = format!(
            "OAuth oauth_consumer_key=\"{}\", oauth_token=\"{}\"",
            self.key, self.token
        );
        let reply = self.api.send(
            method,
            &format!("{}/{path}", self.base),
            &[("Authorization", &signed)],
            Body::None,
        )?;
        self.api.expect(reply)
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        self.send("GET", path)
    }

    fn state(&self) -> Result<Value, String> {
        let cards = self.get(
            "members/me/cards?filter=open&fields=name,due,dueComplete,idBoard,idList,labels,shortUrl,badges",
        )?;
        let boards =
            self.get("members/me/boards?filter=open&fields=name&lists=open&list_fields=name")?;
        Ok(shape(&cards, &boards))
    }

    fn card(&self, message: &Value) -> Result<Value, String> {
        let card = id(message, "card")?;
        let found = self.get(&format!(
            "cards/{card}?fields=desc&checklists=all&checklist_fields=name"
        ))?;
        let lists = found["checklists"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|list| {
                let items = list["checkItems"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|item| {
                        json!({"id": item["id"], "name": item["name"], "done": item["state"] == "complete"})
                    })
                    .collect::<Vec<_>>();
                json!({"name": list["name"], "items": items})
            })
            .collect::<Vec<_>>();
        Ok(json!({"text": found["desc"], "checklists": lists}))
    }

    fn act(&self, message: &Value) -> Result<String, String> {
        match message["act"].as_str().unwrap_or_default() {
            "trello.move" => {
                let (card, list) = (id(message, "card")?, id(message, "list")?);
                self.send("PUT", &format!("cards/{card}?idList={list}"))?;
                let now = self.get(&format!("cards/{card}?fields=name,idList&list=true"))?;
                (now["idList"] == list)
                    .then(|| {
                        format!(
                            "Moved to {}",
                            now["list"]["name"].as_str().unwrap_or("that list")
                        )
                    })
                    .ok_or_else(|| "Trello did not move the card".to_owned())
            }
            "trello.done" => {
                let card = id(message, "card")?;
                let done = message["value"].as_bool().ok_or("a choice is needed")?;
                self.send("PUT", &format!("cards/{card}?dueComplete={done}"))?;
                let now = self.get(&format!("cards/{card}?fields=dueComplete"))?;
                (now["dueComplete"] == done)
                    .then(|| {
                        if done {
                            "The card is done"
                        } else {
                            "The card is not done"
                        }
                        .to_owned()
                    })
                    .ok_or_else(|| "Trello did not change the card".to_owned())
            }
            "trello.check" => {
                let (card, item) = (id(message, "card")?, id(message, "item")?);
                let state = if message["value"].as_bool().ok_or("a choice is needed")? {
                    "complete"
                } else {
                    "incomplete"
                };
                let now = self.send(
                    "PUT",
                    &format!("cards/{card}/checkItem/{item}?state={state}"),
                )?;
                (now["state"] == state)
                    .then(|| {
                        format!(
                            "{} {}",
                            now["name"].as_str().unwrap_or("The item"),
                            if state == "complete" {
                                "is ticked"
                            } else {
                                "is not ticked"
                            }
                        )
                    })
                    .ok_or_else(|| "Trello did not change the item".to_owned())
            }
            "trello.add" => {
                let list = id(message, "list")?;
                let name = words(message, "name")?;
                let mut pairs = vec![("idList", list), ("name", name)];
                if let Some(due) = message["due"].as_str() {
                    when::day_of(due).ok_or("A date looks like 2026-05-31")?;
                    pairs.push(("due", due));
                }
                let made = self.send("POST", &format!("cards?{}", query(&pairs)))?;
                let now = self.get(&format!(
                    "cards/{}?fields=name",
                    made["id"].as_str().ok_or("Trello did not add the card")?
                ))?;
                Ok(format!(
                    "Added {}",
                    now["name"].as_str().unwrap_or("the card")
                ))
            }
            other => Err(format!("unknown Trello action {other}")),
        }
    }
}

fn shape(cards: &Value, boards: &Value) -> Value {
    let mut lists = HashMap::new();
    let boards = boards
        .as_array()
        .into_iter()
        .flatten()
        .map(|board| {
            let own = board["lists"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|list| {
                    lists.insert(list["id"].as_str().unwrap_or_default(), &list["name"]);
                    json!({"id": list["id"], "name": list["name"]})
                })
                .collect::<Vec<_>>();
            json!({"id": board["id"], "name": board["name"], "lists": own})
        })
        .collect::<Vec<_>>();
    let mut shown = cards
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|card| {
            let board = boards.iter().find(|board| board["id"] == card["idBoard"])?;
            let labels = card["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|label| label["name"].as_str().filter(|name| !name.is_empty()))
                .collect::<Vec<_>>();
            Some(json!({
                "id": card["id"],
                "name": card["name"],
                "due": when::utc(&card["due"]),
                "done": card["dueComplete"] == true,
                "board": board["name"],
                "boardId": board["id"],
                "list": lists.get(card["idList"].as_str()?),
                "labels": labels,
                "url": card["shortUrl"],
                "items": card["badges"]["checkItems"].as_u64().unwrap_or(0),
                "ticked": card["badges"]["checkItemsChecked"].as_u64().unwrap_or(0),
            }))
        })
        .collect::<Vec<_>>();
    shown.sort_by_key(|card| {
        (
            card["done"] == true,
            card["due"].is_null(),
            card["due"].as_str().map(str::to_owned),
        )
    });
    shown.truncate(CARDS);
    json!({"state": "ok", "cards": shown, "boards": boards})
}

pub fn state(config: &Arc<Config>) -> Value {
    let Some(account) = config.account("trello") else {
        return json!({"state": "off"});
    };
    Client::of(&account)
        .and_then(|client| client.state())
        .unwrap_or_else(|error| json!({"state": "error", "error": error}))
}

fn client(config: &Config) -> Result<Client, String> {
    Client::of(
        &config
            .account("trello")
            .ok_or("Add Trello in Slate on the PC, under Connections")?,
    )
}

pub fn act(config: &Config, message: &Value) -> Result<Value, String> {
    client(config)?.act(message).map(Value::from)
}

pub fn card(config: &Config, message: &Value) -> Result<Value, String> {
    client(config)?.card(message)
}

#[cfg(test)]
mod tests {
    use super::super::rest::fake;
    use super::*;

    const CARD: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
    const LIST: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";

    fn fake_client(replies: Vec<(u16, &str, String)>) -> (Client, fake::Heard) {
        let (base, heard) = fake::server(replies);
        let client = Client {
            api: Api::new("Trello"),
            base,
            key: "k".to_owned(),
            token: "t".to_owned(),
        };
        (client, heard)
    }

    #[test]
    fn cards_are_sorted_by_due_date_with_their_board_and_list() {
        let shown = shape(
            &json!([
                {"id": "1", "name": "Later", "idBoard": "b", "idList": "l", "due": "2026-03-02T10:00:00.000Z"},
                {"id": "2", "name": "Undated", "idBoard": "b", "idList": "l"},
                {"id": "3", "name": "Soon", "idBoard": "b", "idList": "l", "due": "2026-03-01T10:00:00.000Z"},
                {"id": "4", "name": "Gone", "idBoard": "closed", "idList": "l"},
            ]),
            &json!([{"id": "b", "name": "Board", "lists": [{"id": "l", "name": "Doing"}]}]),
        );
        let names = shown["cards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|card| card["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(names, ["Soon", "Later", "Undated"]);
        assert_eq!(shown["cards"][0]["list"], "Doing");
    }

    #[test]
    fn a_move_is_read_back_and_a_bad_id_never_reaches_the_address() {
        let (client, heard) = fake_client(vec![
            (200, "", "{}".to_owned()),
            (200, "", json!({"idList": "other"}).to_string()),
        ]);
        let moved = json!({"act": "trello.move", "card": CARD, "list": LIST});
        assert_eq!(
            client.act(&moved).unwrap_err(),
            "Trello did not move the card"
        );
        assert!(heard.lock().unwrap()[0].starts_with(&format!("PUT /cards/{CARD}?idList={LIST} ")));
        let bad = json!({"act": "trello.move", "card": "../members/me", "list": LIST});
        assert!(
            client
                .act(&bad)
                .unwrap_err()
                .contains("does not look right")
        );
        assert_eq!(heard.lock().unwrap().len(), 2);
    }
}
