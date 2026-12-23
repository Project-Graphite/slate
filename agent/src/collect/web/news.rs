use super::feed::{self, Item};
use super::{address, fetch, picture, store, time};
use crate::apps;
use crate::config::{self, Config};
use crate::identity::sha256;
use crate::registry::Registry;
use crate::server::hex;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_secs(900);
const RETRY: Duration = Duration::from_secs(300);
const SHOWN: usize = 150;
const MARKS: usize = 2_000;
const RANKED: usize = 15;
const HN: &str = "https://hacker-news.firebaseio.com/v0/";

static FEED: Service = Service {
    id: "feed",
    name: "Feeds",
    about: "RSS and Atom feeds. Each site receives the requests for its own feed",
    group: "Web",
    help: "Paste the address of the feed. Widgets can show one group only",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "the name",
            ask: Ask::Text("Taken from the feed"),
            needed: false,
        },
        Field {
            key: "address",
            title: "the address",
            ask: Ask::Text("https://example.com/feed.xml"),
            needed: true,
        },
        Field {
            key: "group",
            title: "the group",
            ask: Ask::Text("Work, sport, ..."),
            needed: false,
        },
    ],
    topics: &["news"],
    check: check_feed,
};

static HACKER_NEWS: Service = Service {
    id: "hackernews",
    name: "Hacker News",
    about: "The front page of news.ycombinator.com through its public API",
    group: "Web",
    help: "Pick a list and save to add it to the news",
    page: "https://news.ycombinator.com",
    many: false,
    fields: &[Field {
        key: "list",
        title: "the list",
        ask: Ask::Pick(lists),
        needed: true,
    }],
    topics: &["news"],
    check: |account| {
        ranked(account.text("list")).map(|ids| format!("Hacker News lists {} stories", ids.len()))
    },
};

static GUBA: Service = Service {
    id: "guba",
    name: "Stock forums",
    about: "Posts from East Money's Guba forum for one stock. East Money receives the code",
    group: "Web",
    help: "The six digits of the stock, such as 600519",
    page: "https://guba.eastmoney.com",
    many: true,
    fields: &[
        Field {
            key: "code",
            title: "the code",
            ask: Ask::Text("600519"),
            needed: true,
        },
        Field {
            key: "name",
            title: "the name",
            ask: Ask::Text("Shown beside each post"),
            needed: false,
        },
    ],
    topics: &["news"],
    check: |account| {
        let posts = gather(&Want::forum(account), "", "")?.map_or(0, |found| found.items.len());
        Ok(format!("East Money answered with {posts} posts"))
    },
};

fn lists() -> Vec<(String, String)> {
    [("top", "Front page"), ("best", "Best"), ("new", "Newest")]
        .map(|(value, name)| (value.to_owned(), name.to_owned()))
        .into()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Feed,
    Hacker,
    Forum,
}

struct Want {
    id: String,
    kind: Kind,
    name: String,
    group: String,
    target: String,
}

impl Want {
    fn feed(account: &Account) -> Self {
        Self {
            id: account.id.clone(),
            kind: Kind::Feed,
            name: account.text("name").to_owned(),
            group: account.text("group").to_owned(),
            target: account.text("address").to_owned(),
        }
    }

    fn forum(account: &Account) -> Self {
        Self {
            id: account.id.clone(),
            kind: Kind::Forum,
            name: account.text("name").to_owned(),
            group: String::new(),
            target: account.text("code").to_owned(),
        }
    }

    fn home(&self) -> &str {
        match self.kind {
            Kind::Feed => address::split(&self.target).map_or("", |to| to.host),
            Kind::Hacker => "news.ycombinator.com",
            Kind::Forum => "guba.eastmoney.com",
        }
    }
}

fn wanted(config: &Config) -> Vec<Want> {
    let mut wanted = config
        .accounts(FEED.id)
        .iter()
        .map(Want::feed)
        .collect::<Vec<_>>();
    if let Some(account) = config.account(HACKER_NEWS.id) {
        wanted.push(Want {
            id: HACKER_NEWS.id.to_owned(),
            kind: Kind::Hacker,
            name: "Hacker News".to_owned(),
            group: String::new(),
            target: account.text("list").to_owned(),
        });
    }
    wanted.extend(config.accounts(GUBA.id).iter().map(Want::forum));
    wanted
}

struct Found {
    title: String,
    items: Vec<Item>,
    tag: String,
    modified: String,
}

fn ranked(list: &str) -> Result<Vec<u64>, String> {
    let list = match list {
        "best" => "beststories",
        "new" => "newstories",
        _ => "topstories",
    };
    let found = fetch::json(&format!("{HN}{list}.json"))?;
    Ok(found
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect())
}

fn story(story: &Value) -> Option<Item> {
    let id = story["id"].as_u64()?;
    let discussion = format!("https://news.ycombinator.com/item?id={id}");
    Some(Item {
        key: id.to_string(),
        title: feed::plain(story["title"].as_str()?),
        link: Some(story["url"].as_str().map_or(discussion, str::to_owned)),
        at: story["time"].as_u64().unwrap_or_default() * 1_000,
        picture: None,
        body: story["text"].as_str().unwrap_or_default().to_owned(),
        meta: format!(
            "{} points, {} comments",
            story["score"].as_u64().unwrap_or_default(),
            story["descendants"].as_u64().unwrap_or_default()
        ),
    })
}

fn posts(page: &str, code: &str) -> Result<Vec<Item>, String> {
    let list = page
        .split_once("var article_list")
        .and_then(|(_, rest)| rest.trim_start().strip_prefix('='))
        .and_then(|rest| {
            serde_json::Deserializer::from_str(rest)
                .into_iter::<Value>()
                .next()?
                .ok()
        })
        .ok_or("East Money did not send the list of posts")?;
    Ok(list["re"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|post| post["post_top_status"].as_u64().unwrap_or(0) == 0)
        .filter_map(|post| {
            let id = post["post_id"].as_u64()?;
            Some(Item {
                key: id.to_string(),
                title: feed::plain(post["post_title"].as_str()?),
                link: Some(format!("https://guba.eastmoney.com/news,{code},{id}.html")),
                at: post["post_publish_time"]
                    .as_str()
                    .and_then(|at| time::read(&format!("{at} +08:00")))
                    .unwrap_or_default(),
                picture: None,
                body: String::new(),
                meta: format!(
                    "{} reads, {} replies",
                    post["post_click_count"].as_u64().unwrap_or_default(),
                    post["post_comment_count"].as_u64().unwrap_or_default()
                ),
            })
        })
        .take(RANKED)
        .collect())
}

fn gather(want: &Want, tag: &str, modified: &str) -> Result<Option<Found>, String> {
    let found = |title: String, items| {
        Some(Found {
            title,
            items,
            tag: String::new(),
            modified: String::new(),
        })
    };
    Ok(match want.kind {
        Kind::Feed => {
            let mut headers = vec![(
                "Accept",
                "application/rss+xml, application/atom+xml, application/xml, text/xml, */*",
            )];
            if !tag.is_empty() {
                headers.push(("If-None-Match", tag));
            }
            if !modified.is_empty() {
                headers.push(("If-Modified-Since", modified));
            }
            let answer = fetch::get(
                &want.target,
                &headers,
                4 * fetch::PAGE,
                fetch::Reach::Near(want.home()),
            )?;
            if answer.status == 304 {
                None
            } else {
                let (title, items) = feed::parse(&answer.text(), &answer.url)?;
                Some(Found {
                    title,
                    items,
                    tag: answer.tag,
                    modified: answer.modified,
                })
            }
        }
        Kind::Hacker => {
            let mut items = Vec::new();
            for id in ranked(&want.target)?.into_iter().take(RANKED) {
                items.extend(story(&fetch::json(&format!("{HN}item/{id}.json"))?));
            }
            found(want.name.clone(), items)
        }
        Kind::Forum => {
            let code = &want.target;
            if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err("A stock code is six digits".to_owned());
            }
            let page = fetch::get(
                &format!("https://guba.eastmoney.com/list,{code},f.html"),
                &[],
                fetch::PAGE,
                fetch::Reach::Any,
            )?;
            found(format!("Guba {code}"), posts(&page.text(), code)?)
        }
    })
}

fn check_feed(account: &Account) -> Result<String, String> {
    let found = gather(&Want::feed(account), "", "")?.ok_or("The feed sent nothing")?;
    Ok(format!(
        "{} answered with {} items",
        found.title,
        found.items.len()
    ))
}

struct Source {
    target: String,
    title: String,
    items: Vec<(String, Item)>,
    tag: String,
    modified: String,
    due: Instant,
    error: Option<String>,
}

#[derive(Default)]
struct State {
    sources: HashMap<String, Source>,
    read: Vec<String>,
}

struct News {
    config: Arc<Config>,
    state: Mutex<State>,
}

fn id(source: &str, key: &str) -> String {
    hex(&sha256(format!("{source}\n{key}").as_bytes())[..8])
}

impl News {
    fn open(config: Arc<Config>) -> Self {
        let read = store::kept(&config.folder().join("news-read.json"));
        Self {
            config,
            state: Mutex::new(State {
                read,
                ..State::default()
            }),
        }
    }

    fn mark(&self, ids: impl IntoIterator<Item = String>) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        for id in ids {
            if !state.read.contains(&id) {
                state.read.push(id);
            }
        }
        let extra = state.read.len().saturating_sub(MARKS);
        state.read.drain(..extra);
        config::write(
            &self.config.folder().join("news-read.json"),
            json!(state.read).to_string().as_bytes(),
        )
        .map_err(|error| format!("Slate could not save it: {error}"))
    }

    fn refresh(&self, mut changed: impl FnMut()) {
        for want in wanted(&self.config) {
            let (tag, modified) = {
                let state = self.state.lock().unwrap();
                match state.sources.get(&want.id) {
                    Some(source) if source.target == want.target => {
                        if Instant::now() < source.due {
                            continue;
                        }
                        (source.tag.clone(), source.modified.clone())
                    }
                    _ => Default::default(),
                }
            };
            let done = gather(&want, &tag, &modified);
            let mut state = self.state.lock().unwrap();
            let source = state
                .sources
                .entry(want.id.clone())
                .or_insert_with(|| Source {
                    target: String::new(),
                    title: String::new(),
                    items: Vec::new(),
                    tag: String::new(),
                    modified: String::new(),
                    due: Instant::now(),
                    error: None,
                });
            if source.target != want.target {
                source.items.clear();
                source.target.clone_from(&want.target);
            }
            source.due = Instant::now() + if done.is_ok() { FRESH } else { RETRY };
            match done {
                Ok(found) => {
                    source.error = None;
                    if let Some(found) = found {
                        source.title = found.title;
                        source.tag = found.tag;
                        source.modified = found.modified;
                        source.items = found
                            .items
                            .into_iter()
                            .map(|item| (id(&want.id, &item.key), item))
                            .collect();
                    }
                }
                Err(why) => source.error = Some(why),
            }
            drop(state);
            changed();
        }
    }

    fn state(&self) -> Value {
        let wanted = wanted(&self.config);
        if wanted.is_empty() {
            return json!({"setup": false});
        }
        let state = self.state.lock().unwrap();
        let mut items = Vec::new();
        let mut errors = Vec::new();
        for want in &wanted {
            let Some(source) = state.sources.get(&want.id) else {
                continue;
            };
            let name = if want.name.is_empty() {
                &source.title
            } else {
                &want.name
            };
            if let Some(why) = &source.error {
                errors.push(format!(
                    "{}: {why}",
                    if name.is_empty() { want.home() } else { name }
                ));
            }
            let kind = match want.kind {
                Kind::Feed => "feed",
                Kind::Hacker => "hn",
                Kind::Forum => "forum",
            };
            for (id, item) in &source.items {
                items.push((
                    item.at,
                    json!({
                        "id": id,
                        "source": name,
                        "group": want.group,
                        "kind": kind,
                        "title": item.title,
                        "at": item.at,
                        "meta": item.meta,
                        "picture": item.picture.is_some(),
                        "link": item.link.is_some(),
                        "read": state.read.contains(id),
                    }),
                ));
            }
        }
        items.sort_by_key(|item| std::cmp::Reverse(item.0));
        items.truncate(SHOWN);
        json!({
            "setup": true,
            "items": items.into_iter().map(|item| item.1).collect::<Vec<_>>(),
            "errors": errors,
        })
    }

    fn find(&self, wanted_id: &str) -> Result<(Item, String, String), String> {
        let homes = wanted(&self.config);
        let state = self.state.lock().unwrap();
        homes
            .iter()
            .find_map(|want| {
                let source = state.sources.get(&want.id)?;
                let (_, item) = source.items.iter().find(|(id, _)| id == wanted_id)?;
                let name = if want.name.is_empty() {
                    &source.title
                } else {
                    &want.name
                };
                Some((item.clone(), name.clone(), want.home().to_owned()))
            })
            .ok_or_else(|| "That item is no longer in the list".to_owned())
    }

    fn article(&self, item: Item, source: String, home: &str) -> Value {
        let mut paragraphs = feed::paragraphs(&item.body, false);
        let length = |text: &[String]| text.iter().map(String::len).sum::<usize>();
        let mut why = None;
        if length(&paragraphs) < 600
            && let Some(link) = &item.link
        {
            match fetch::get(link, &[], fetch::PAGE, fetch::Reach::Near(home)) {
                Ok(page) if page.kind.contains("html") => {
                    let full = feed::paragraphs(&page.text(), true);
                    if length(&full) > length(&paragraphs) {
                        paragraphs = full;
                    }
                }
                Ok(_) => why = Some("The link is not a page of text".to_owned()),
                Err(error) => why = Some(error),
            }
        }
        json!({
            "title": item.title,
            "source": source,
            "at": item.at,
            "meta": item.meta,
            "paragraphs": paragraphs,
            "why": why,
        })
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        let wanted_id = message["id"].as_str().unwrap_or_default();
        match action {
            "news.read" => {
                self.find(wanted_id)?;
                self.mark([wanted_id.to_owned()])?;
                Ok("Marked as read".into())
            }
            "news.readall" => {
                let every = self
                    .state
                    .lock()
                    .unwrap()
                    .sources
                    .values()
                    .flat_map(|source| source.items.iter().map(|(id, _)| id.clone()))
                    .collect::<Vec<_>>();
                let chosen = message["ids"].as_array().map(|ids| {
                    ids.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                });
                self.mark(chosen.map_or(every.clone(), |chosen| {
                    chosen.into_iter().filter(|id| every.contains(id)).collect()
                }))?;
                Ok("Marked as read".into())
            }
            "news.refresh" => {
                for source in self.state.lock().unwrap().sources.values_mut() {
                    source.due = Instant::now();
                }
                Ok("Reading the sources again".into())
            }
            "news.open" => {
                let (item, _, _) = self.find(wanted_id)?;
                let link = item.link.ok_or("This item has no page")?;
                let done = match message["on"].as_str() {
                    Some("tablet") => json!({"url": link}),
                    _ => apps::open_link(&link)?.into(),
                };
                self.mark([wanted_id.to_owned()])?;
                Ok(done)
            }
            "news.article" => {
                let (item, source, home) = self.find(wanted_id)?;
                self.mark([wanted_id.to_owned()])?;
                Ok(self.article(item, source, &home))
            }
            "news.picture" => {
                let (item, _, home) = self.find(wanted_id)?;
                picture::fetched(&item.picture.ok_or("This item has no picture")?, &home, 640)
            }
            other => Err(format!("unknown action {other}")),
        }
    }
}

pub fn register(registry: &mut Registry) {
    registry.service(&FEED);
    registry.service(&HACKER_NEWS);
    registry.service(&GUBA);
    let news = Arc::new(News::open(registry.config.clone()));
    let (acting, hub) = (news.clone(), registry.hub.clone());
    registry.family("news", &["news"], move |message| {
        let done = acting.act(message);
        if message["act"] == "news.article" {
            hub.poke("news");
        }
        done
    });
    registry.topic("news", move |hub| {
        let publishing = hub.clone();
        hub.collect("news", Duration::from_secs(20), move || {
            news.refresh(|| publishing.publish("news", &news.state()));
            Some(news.state())
        })
    });
}

#[cfg(test)]
mod tests {
    use super::super::fetch::tests::{reply, serve};
    use super::*;
    use crate::collect::web::scratch;
    use crate::services::Entry;

    #[test]
    fn a_feed_with_whole_articles_in_it_is_still_read() {
        let body = format!(
            "<rss version=\"2.0\"><channel><title>Long</title><item><guid>1</guid><title>One</title><description>{}</description></item></channel></rss>",
            "word ".repeat(1_000_000)
        );
        let server = serve(vec![reply("200 OK", "", &body)]);
        let folder = scratch("news-long");
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        config
            .update(|settings| {
                settings.services.insert(
                    "feed".to_owned(),
                    vec![Entry {
                        id: "a".to_owned(),
                        values: [("address".to_owned(), server)].into(),
                    }],
                );
            })
            .unwrap();
        let news = News::open(config);
        news.refresh(|| {});
        assert_eq!(news.state()["items"][0]["title"], "One");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_feed_is_read_once_listed_and_marked() {
        let body = "<rss version=\"2.0\"><channel><title>Daily</title><item><guid>1</guid><title>One</title><link>/1</link><description>Words</description></item></channel></rss>";
        let server = serve(vec![reply("200 OK", "", body)]);
        let folder = scratch("news");
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        config
            .update(|settings| {
                settings.services.insert(
                    "feed".to_owned(),
                    vec![Entry {
                        id: "a".to_owned(),
                        values: [("address".to_owned(), server)].into(),
                    }],
                );
            })
            .unwrap();
        let news = News::open(config.clone());
        let mut changes = 0;
        news.refresh(|| changes += 1);
        news.refresh(|| changes += 1);
        assert_eq!(changes, 1);
        let listed = news.state();
        let item = &listed["items"][0];
        assert_eq!(
            (item["source"].as_str(), item["read"].as_bool()),
            (Some("Daily"), Some(false))
        );
        let id = item["id"].as_str().unwrap();
        news.act(&json!({"act": "news.readall", "ids": [id, "nonsense"]}))
            .unwrap();
        assert_eq!(News::open(config).state.lock().unwrap().read, [id]);
        assert_eq!(news.state()["items"][0]["read"], true);
        assert!(
            news.act(&json!({"act": "news.open", "id": "nonsense"}))
                .is_err()
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn forum_posts_are_read_from_the_page_without_pinned_ones() {
        let page = r#"x<script>var article_list={"re":[{"post_id":1,"post_title":"pinned","post_top_status":1},{"post_id":2,"post_title":"看好","post_publish_time":"2026-01-01 20:00:00","post_click_count":5,"post_comment_count":1}]};   var other=1;</script>"#;
        let posts = posts(page, "600519").unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(
            (posts[0].title.as_str(), posts[0].at),
            ("看好", 1_767_268_800_000)
        );
        assert_eq!(
            posts[0].link.as_deref(),
            Some("https://guba.eastmoney.com/news,600519,2.html")
        );
        assert!(super::posts("<html></html>", "600519").is_err());
    }
}
