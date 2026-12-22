use crate::config::Config;
use crate::credentials;
use crate::mods::Mod;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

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
        if self.service == crate::collect::calendar::SERVICE.id && key == "token" {
            return credentials::STRATA.to_owned();
        }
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

impl Config {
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
    pub all: Vec<&'static Service>,
    checked: Mutex<HashMap<String, Result<String, String>>>,
    pub owners: HashMap<&'static str, &'static Mod>,
}

impl Services {
    fn find(&self, id: &str) -> Result<&'static Service, String> {
        self.all
            .iter()
            .find(|service| service.id == id)
            .copied()
            .ok_or_else(|| format!("unknown service {id}"))
    }

    pub fn topics(&self, id: &str) -> &'static [&'static str] {
        self.find(id).map_or(&[], |service| service.topics)
    }

    fn off(&self, config: &Config, service: &str) -> Option<&'static Mod> {
        self.owners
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
        self.all
            .iter()
            .map(|service| {
                json!({
                    "id": service.id,
                    "name": service.name,
                    "about": service.about,
                    "group": service.group,
                    "help": service.help,
                    "page": !service.page.is_empty(),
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
            "service.page" => crate::apps::open_link(service.page),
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
    fn a_service_is_saved_checked_and_forgotten_without_its_secret_in_the_settings() {
        let folder = std::env::temp_dir().join(format!("slate-services-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        let services = Services {
            all: vec![&PRINTER],
            ..Services::default()
        };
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
