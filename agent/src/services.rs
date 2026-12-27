use crate::clipboard;
use crate::collect::clipboard::copy;
use crate::collect::library::spotify_web;
use crate::config::Config;
use crate::credentials;
use crate::mods::Mod;
use crate::removed;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, RwLock};

pub enum Ask {
    Text(&'static str),
    Secret(&'static str),
    Lines(&'static str),
    Switch,
    Pick(fn() -> Vec<(String, String)>),
}

pub struct Field {
    pub key: &'static str,
    pub title: &'static str,
    pub ask: Ask,
    pub needed: bool,
}

pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub group: &'static str,
    pub help: &'static str,
    pub page: &'static str,
    pub many: bool,
    pub fields: &'static [Field],
    pub topics: &'static [&'static str],
    pub check: fn(&Account) -> Result<String, String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub values: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct Account {
    service: String,
    pub id: String,
    values: BTreeMap<String, String>,
}

impl Account {
    fn new(service: &str, entry: &Entry) -> Self {
        Self {
            service: service.to_owned(),
            id: entry.id.clone(),
            values: entry.values.clone(),
        }
    }

    pub fn values(&self) -> &BTreeMap<String, String> {
        &self.values
    }

    pub fn service(&self) -> &str {
        &self.service
    }

    pub fn text(&self, key: &str) -> &str {
        self.values.get(key).map_or("", String::as_str)
    }

    pub fn lines(&self, key: &str) -> Vec<&str> {
        self.text(key)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect()
    }

    pub fn on(&self, key: &str) -> bool {
        self.text(key) == "yes"
    }

    fn place(&self, key: &str) -> String {
        format!("Slate/{}/{}/{key}", self.service, self.id)
    }

    pub fn secret(&self, key: &str) -> Option<String> {
        credentials::read_named(&self.place(key))
    }

    pub fn keep_secret(&self, key: &str, secret: &str) -> Result<(), String> {
        credentials::write_named(&self.place(key), secret).map_err(|error| error.message())
    }

    fn drop_secret(&self, key: &str) {
        let _ = credentials::delete_named(&self.place(key));
    }
}

const REMOVED: [&str; 23] = [
    "camera",
    "charger",
    "feed",
    "gitea",
    "hackernews",
    "hermes",
    "homeassistant",
    "jellyfin",
    "llama-swap",
    "lmstudio",
    "mail",
    "mqtt",
    "mqttaction",
    "mqttvalue",
    "notices",
    "ollama-server",
    "plex",
    "printer",
    "radio",
    "slack",
    "tabletsound",
    "trello",
    "webhooks",
];

impl Config {
    pub fn forget_removed(&self) {
        REMOVED.iter().for_each(|service| self.forget(service));
        let (mut routines, mut voice) =
            self.read(|settings| (settings.routines.clone(), settings.voice.clone()));
        let before = json!([routines, voice]);
        routines.forget_removed();
        voice.forget_removed();
        if json!([routines, voice]) != before
            && let Err(error) = self.update(|settings| {
                settings.routines = routines;
                settings.voice = voice;
            })
        {
            crate::log::write(&format!("the settings were not saved: {error}"));
        }
        for file in removed::FILES {
            if let Err(error) = std::fs::remove_file(self.folder().join(file))
                && error.kind() != std::io::ErrorKind::NotFound
            {
                crate::log::write(&format!("{file} stays: {error}"));
            }
        }
    }

    pub fn bring_strata(&self) {
        let is_hidden = self.read(|settings| settings.calendar.hidden.contains("strata"));
        if (is_hidden || self.read(|settings| settings.calendar.colours.contains_key("strata")))
            && let Err(error) = self.update(|settings| {
                let prefs = &mut settings.calendar;
                if prefs.hidden.remove("strata") {
                    prefs.hidden.insert("agenda".to_owned());
                }
                if let Some(colour) = prefs.colours.remove("strata") {
                    prefs.colours.insert("agenda".to_owned(), colour);
                }
            })
        {
            crate::log::write(&format!("the settings were not saved: {error}"));
        }
        if let Some(account) = self.account("strata")
            && let Some(token) = credentials::read_named("Slate/Strata")
            && account.keep_secret("token", &token).is_ok()
        {
            let _ = credentials::delete_named("Slate/Strata");
        }
        self.bring_strata_links();
    }

    fn bring_strata_links(&self) {
        let pad = std::fs::read(self.folder().join("pad.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .unwrap_or_default();
        let mut notes = pad["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|one| one["strata"].is_object())
            .filter_map(|one| Some((one["id"].as_str()?.to_owned(), one["strata"].clone())))
            .collect::<Map<_, _>>();
        let place = self.folder().join("mods-data").join("strata");
        let links = place.join("links.json");
        if notes.is_empty() || links.exists() {
            return;
        }
        for link in notes.values_mut() {
            (link["name"], link["body"]) = (link["title"].clone(), link["text"].clone());
        }
        if let Err(error) = std::fs::create_dir_all(place).and_then(|()| {
            crate::config::write(&links, json!({"notes": notes}).to_string().as_bytes())
        }) {
            crate::log::write(&format!("the links to Strata were not kept: {error}"));
            return;
        }
        if pad["strata"] == true
            && let Some(account) = self.account("strata")
            && let Err(why) = self.remember(&account, "notes", "yes")
        {
            crate::log::write(&why);
        }
    }

    pub fn forget(&self, service: &str) {
        if !self.read(|settings| settings.services.contains_key(service)) {
            return;
        }
        if let Err(error) = credentials::forget(&format!("Slate/{service}/")) {
            crate::log::write(&format!(
                "the sign-ins of {service} stay: {}",
                error.message()
            ));
        } else if let Err(error) = self.update(|settings| {
            settings.services.remove(service);
        }) {
            crate::log::write(&format!("the settings were not saved: {error}"));
        }
    }

    pub fn accounts(&self, service: &str) -> Vec<Account> {
        self.read(|settings| {
            settings
                .services
                .get(service)
                .into_iter()
                .flatten()
                .map(|entry| Account::new(service, entry))
                .collect()
        })
    }

    pub fn account(&self, service: &str) -> Option<Account> {
        self.accounts(service).into_iter().next()
    }

    pub fn remember(&self, account: &Account, key: &str, value: &str) -> Result<(), String> {
        self.update(|settings| {
            for entry in settings
                .services
                .entry(account.service.clone())
                .or_default()
            {
                if entry.id == account.id {
                    entry.values.insert(key.to_owned(), value.to_owned());
                }
            }
        })
        .map_err(|error| format!("The settings were not saved: {error}"))
    }
}

#[derive(Default)]
pub struct Services {
    all: RwLock<Vec<&'static Service>>,
    checked: Mutex<HashMap<String, Result<String, String>>>,
    owners: RwLock<HashMap<&'static str, &'static Mod>>,
}

impl Services {
    pub fn add(&self, more: impl IntoIterator<Item = &'static Service>) {
        self.all.write().unwrap().extend(more);
    }

    pub fn abandon(&self, id: &str) {
        self.all.write().unwrap().retain(|service| service.id != id);
    }

    pub fn own(&self, owners: HashMap<&'static str, &'static Mod>) {
        *self.owners.write().unwrap() = owners;
    }

    pub fn all(&self) -> Vec<&'static Service> {
        self.all.read().unwrap().clone()
    }

    fn find(&self, id: &str) -> Result<&'static Service, String> {
        self.all()
            .into_iter()
            .find(|service| service.id == id)
            .ok_or_else(|| format!("unknown service {id}"))
    }

    pub fn topics(&self, id: &str) -> &'static [&'static str] {
        self.find(id).map_or(&[], |service| service.topics)
    }

    fn off(&self, config: &Config, service: &str) -> Option<&'static Mod> {
        self.owners
            .read()
            .unwrap()
            .get(service)
            .copied()
            .filter(|one| !config.allows(one.id))
    }

    pub fn last(&self, config: &Config, ids: &[&str]) -> Option<Result<String, String>> {
        let checked = self.checked.lock().unwrap();
        let done = ids
            .iter()
            .flat_map(|id| config.accounts(id))
            .filter_map(|account| checked.get(&account.id))
            .collect::<Vec<_>>();
        done.iter()
            .find(|done| done.is_err())
            .or(done.first())
            .map(|done| (*done).clone())
    }

    pub fn check_all(&self, config: &Config, ids: &[&str]) {
        for service in ids.iter().filter_map(|id| self.find(id).ok()) {
            for account in config.accounts(service.id) {
                let _ = self.check(service, &account);
            }
        }
    }

    pub fn state(&self, config: &Config) -> Value {
        let checked = self.checked.lock().unwrap();
        self.all()
            .into_iter()
            .map(|service| {
                json!({
                    "id": service.id,
                    "name": service.name,
                    "about": service.about,
                    "group": service.group,
                    "help": service.help,
                    "page": !service.page.is_empty(),
                    "paste": pasted(service.id).is_some(),
                    "many": service.many,
                    "fields": service.fields.iter().map(shown).collect::<Vec<_>>(),
                    "entries": config
                        .accounts(service.id)
                        .iter()
                        .map(|account| {
                            let readable = self.off(config, service.id).is_none();
                            entry(service, account, checked.get(&account.id), readable)
                        })
                        .collect::<Vec<_>>(),
                })
            })
            .collect()
    }

    pub fn act(&self, config: &Config, body: &Value) -> Result<String, String> {
        let service = self.find(body["service"].as_str().unwrap_or_default())?;
        let known = body["id"].as_str().and_then(|id| {
            config
                .accounts(service.id)
                .into_iter()
                .find(|account| account.id == id)
        });
        match body["do"].as_str().unwrap_or_default() {
            "service.save" => self.save(config, service, known, &body["values"]),
            "service.check" => {
                if let Some(one) = self.off(config, service.id) {
                    return Err(format!("{} is switched off in Slate on the PC", one.name));
                }
                self.check(service, &known.ok_or("That is no longer set up")?)
            }
            "service.remove" => {
                let account = known.ok_or("That is no longer set up")?;
                config
                    .update(|settings| {
                        if let Some(entries) = settings.services.get_mut(service.id) {
                            entries.retain(|entry| entry.id != account.id);
                        }
                    })
                    .map_err(|error| format!("The settings were not saved: {error}"))?;
                for field in service.fields {
                    account.drop_secret(field.key);
                }
                self.checked.lock().unwrap().remove(&account.id);
                Ok(format!("{} is removed", title(service, &account)))
            }
            "service.page" => {
                let carried = carried(service.id);
                if let Some(text) = &carried {
                    copy(text)?;
                }
                let said = crate::apps::open_link(service.page)?;
                Ok(carried.map_or(said, |text| format!("{text} is on the clipboard")))
            }
            "service.paste" => {
                let key = pasted(service.id).ok_or("Nothing is pasted there")?;
                let text = clipboard::text().unwrap_or_default();
                let text = text.trim();
                if !is_key(text) {
                    return Err(format!(
                        "The clipboard holds no {}. Copy it on the page first",
                        service
                            .fields
                            .iter()
                            .find(|field| field.key == key)
                            .map_or("key", |field| field.title)
                    ));
                }
                self.save(config, service, known, &json!({ key: text }))
            }
            other => Err(format!("unknown request {other}")),
        }
    }

    fn save(
        &self,
        config: &Config,
        service: &'static Service,
        known: Option<Account>,
        given: &Value,
    ) -> Result<String, String> {
        let account = known
            .or_else(|| {
                (!service.many)
                    .then(|| config.account(service.id))
                    .flatten()
            })
            .unwrap_or_else(|| Account::new(service.id, &fresh()));
        let mut entry = Entry {
            id: account.id.clone(),
            values: account.values.clone(),
        };
        let off = self.off(config, service.id);
        let kept = off.is_some()
            && config
                .accounts(service.id)
                .iter()
                .any(|one| one.id == account.id);
        let mut secrets = Vec::new();
        for field in service.fields {
            let value = given[field.key].as_str().map(str::trim);
            if let Ask::Secret(_) = field.ask {
                match value.filter(|value| !value.is_empty()) {
                    Some(value) => secrets.push((field.key, value)),
                    None if field.needed && !kept && account.secret(field.key).is_none() => {
                        return Err(format!("Fill in {}", field.title));
                    }
                    None => {}
                }
                continue;
            }
            if let Some(value) = value {
                entry.values.insert(field.key.to_owned(), value.to_owned());
            }
            if field.needed && entry.values.get(field.key).is_none_or(String::is_empty) {
                return Err(format!("Fill in {}", field.title));
            }
        }
        for (key, secret) in secrets {
            account.keep_secret(key, secret)?;
        }
        let account = Account::new(service.id, &entry);
        config
            .update(|settings| {
                let entries = settings.services.entry(service.id.to_owned()).or_default();
                match entries.iter_mut().find(|known| known.id == entry.id) {
                    Some(known) => *known = entry,
                    None => entries.push(entry),
                }
            })
            .map_err(|error| format!("The settings were not saved: {error}"))?;
        if let Some(one) = off {
            return Ok(format!("Saved. Switch {} on to use it", one.name));
        }
        self.check(service, &account)
            .map_err(|why| format!("Saved, but it does not work yet. {why}"))
    }

    fn check(&self, service: &Service, account: &Account) -> Result<String, String> {
        let done = (service.check)(account);
        self.checked
            .lock()
            .unwrap()
            .insert(account.id.clone(), done.clone());
        done
    }
}

fn fresh() -> Entry {
    let mut bytes = [0; 6];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes)
        .expect("Windows gives random bytes");
    Entry {
        id: bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        values: BTreeMap::new(),
    }
}

fn pasted(service: &str) -> Option<&'static str> {
    match service {
        "steam" => Some("key"),
        "spotify" => Some("client"),
        _ => None,
    }
}

fn carried(service: &str) -> Option<String> {
    match service {
        "steam" => Some("localhost".to_owned()),
        "spotify" => Some(spotify_web::redirect()),
        _ => None,
    }
}

fn is_key(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn title(service: &Service, account: &Account) -> String {
    match account.text("name") {
        "" => service.name.to_owned(),
        name => name.to_owned(),
    }
}

fn shown(field: &Field) -> Value {
    let (kind, hint, choices) = match &field.ask {
        Ask::Text(hint) => ("text", *hint, None),
        Ask::Secret(hint) => ("secret", *hint, None),
        Ask::Lines(hint) => ("lines", *hint, None),
        Ask::Switch => ("switch", "", None),
        Ask::Pick(choices) => ("pick", "", Some(choices())),
    };
    json!({"key": field.key, "title": field.title, "kind": kind, "hint": hint, "choices": choices, "needed": field.needed})
}

fn entry(
    service: &Service,
    account: &Account,
    checked: Option<&Result<String, String>>,
    readable: bool,
) -> Value {
    let secrets = service
        .fields
        .iter()
        .filter(|field| readable && matches!(field.ask, Ask::Secret(_)))
        .map(|field| {
            (
                field.key.to_owned(),
                account.secret(field.key).is_some().into(),
            )
        })
        .collect::<Map<_, _>>();
    json!({
        "id": account.id,
        "title": title(service, account),
        "values": account.values,
        "secrets": secrets,
        "ok": checked.map(Result::is_ok),
        "said": checked.map(|done| match done { Ok(said) | Err(said) => said }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    static PRINTER: Service = Service {
        id: "test-printer",
        name: "Test printer",
        about: "",
        group: "Tests",
        help: "",
        page: "",
        many: true,
        fields: &[
            Field {
                key: "name",
                title: "the name",
                ask: Ask::Text("Workshop"),
                needed: true,
            },
            Field {
                key: "code",
                title: "the access code",
                ask: Ask::Secret(""),
                needed: true,
            },
        ],
        topics: &[],
        check: |account| match account.secret("code").as_deref() {
            Some("right") => Ok(format!("{} answered", account.text("name"))),
            _ => Err("The code is wrong".to_owned()),
        },
    };

    #[test]
    fn what_was_linked_to_strata_before_the_mod_stays_linked() {
        let folder = std::env::temp_dir().join(format!("slate-links-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        std::fs::write(
            folder.join("pad.json"),
            r#"{"strata": true, "notes": [{"id": "a", "strata": {"id": "ra", "title": "T", "text": "x"}}, {"id": "b"}], "habits": []}"#,
        )
        .unwrap();
        config.bring_strata_links();
        let links = folder.join("mods-data").join("strata").join("links.json");
        let read = || serde_json::from_slice::<Value>(&std::fs::read(&links).unwrap()).unwrap();
        assert_eq!(
            read(),
            json!({"notes": {"a": {"id": "ra", "title": "T", "text": "x", "name": "T", "body": "x"}}})
        );
        std::fs::write(&links, "{}").unwrap();
        config.bring_strata_links();
        assert_eq!(read(), json!({}));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn rules_commands_and_files_of_removed_parts_go_and_the_rest_stays() {
        let folder = std::env::temp_dir().join(format!("slate-forgotten-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let run = |act: &str| json!({"kind": "run", "run": {"act": act}});
        let lock = run("pc.lock");
        let app = json!({"kind": "app", "name": "Code"});
        let at_home = json!({"kind": "home", "arg": "light.desk", "op": "on"});
        let hours = json!({"kind": "screentime", "op": ">", "value": 4.0});
        let either = json!({"kind": "any", "of": [at_home, app]});
        let old = json!({
            "off": ["news"],
            "routines": {
                "time": {"on": true, "idle": 5},
                "rules": [
                    {"id": "keep", "name": "Keep", "when": app, "then": [run("radio.stop"), lock]},
                    {"id": "part", "name": "Part", "when": either, "then": [lock], "after": [run("ha.toggle")]},
                    {"id": "home", "name": "Home", "when": at_home, "then": [lock]},
                    {"id": "both", "name": "Both", "when": {"kind": "all", "of": [app, hours]}, "then": [lock]},
                    {"id": "empty", "name": "Empty", "when": app, "then": [run("pad.water.drink")]},
                ],
            },
            "voice": {"own": [
                {"id": "gone", "name": "Radio", "say": ["radio"], "then": [run("radio.play")]},
                {"id": "lock", "name": "Lock", "say": ["lock"], "then": [lock]},
            ]},
        });
        std::fs::write(folder.join("config.json"), old.to_string()).unwrap();
        for file in removed::FILES {
            std::fs::write(folder.join(file), "{}").unwrap();
        }
        Config::at(folder.clone()).unwrap().forget_removed();
        let left = json!(
            Config::at(folder.clone())
                .unwrap()
                .read(crate::config::Settings::clone)
        );
        let names = |list: &Value| {
            list.as_array()
                .unwrap()
                .iter()
                .map(|one| one["id"].clone())
                .collect::<Vec<_>>()
        };
        let rules = &left["routines"]["rules"];
        assert_eq!(names(rules), ["keep", "part"]);
        assert_eq!(rules[0]["then"].as_array().unwrap().len(), 1);
        assert_eq!(rules[1]["when"]["of"].as_array().unwrap().len(), 1);
        assert_eq!(rules[1]["after"], json!([]));
        assert_eq!(names(&left["voice"]["own"]), ["lock"]);
        assert!(!removed::FILES.iter().any(|file| folder.join(file).exists()));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_something_shaped_like_a_key_is_taken_from_the_clipboard() {
        assert!(is_key("0123456789abcdef0123456789ABCDEF"));
        assert!(!is_key("0123456789abcdef"));
        assert!(!is_key("a private note of exactly 32 cha"));
    }

    #[test]
    fn a_service_is_saved_checked_and_forgotten_without_its_secret_in_the_settings() {
        let folder = std::env::temp_dir().join(format!("slate-services-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        let services = Services::default();
        services.add([&PRINTER]);
        let save = |id: Value, values: Value| {
            services.act(
                &config,
                &json!({"do": "service.save", "service": "test-printer", "id": id, "values": values}),
            )
        };
        assert_eq!(
            save(Value::Null, json!({"name": "Attic"})).unwrap_err(),
            "Fill in the access code"
        );
        let wrong = save(Value::Null, json!({"name": "Attic", "code": "no"})).unwrap_err();
        assert_eq!(wrong, "Saved, but it does not work yet. The code is wrong");
        let account = config.account("test-printer").unwrap();
        assert_eq!(
            save(json!(account.id), json!({"code": "right"})).unwrap(),
            "Attic answered"
        );
        assert_eq!(config.accounts("test-printer").len(), 1);
        let written = std::fs::read_to_string(folder.join("config.json")).unwrap();
        let state = services.state(&config);
        assert!(!written.contains("right") && !state.to_string().contains("right"));
        assert_eq!(state[0]["entries"][0]["secrets"]["code"], true);
        services
            .act(
                &config,
                &json!({"do": "service.remove", "service": "test-printer", "id": account.id}),
            )
            .unwrap();
        assert!(config.account("test-printer").is_none() && account.secret("code").is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
