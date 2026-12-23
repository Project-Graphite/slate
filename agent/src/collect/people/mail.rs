use super::imap::Imap;
use super::mime;
use super::rest::words;
use crate::config::Config;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const NEWEST: usize = 8;
const FOLDERS: usize = 8;
const PROVIDERS: [(&str, &str, &str); 7] = [
    ("", "Other", ""),
    ("gmail", "Gmail", "imap.gmail.com"),
    ("outlook", "Outlook.com or Hotmail", "outlook.office365.com"),
    ("icloud", "iCloud", "imap.mail.me.com"),
    ("yahoo", "Yahoo", "imap.mail.yahoo.com"),
    ("fastmail", "Fastmail", "imap.fastmail.com"),
    ("zoho", "Zoho", "imap.zoho.com"),
];

pub static SERVICE: Service = Service {
    id: "mail",
    name: "Mail",
    about: "Unread mail in your accounts",
    group: "Work and people",
    help: "Use an app password, not your normal password. Gmail, iCloud, Yahoo and Fastmail make one in their security settings. Outlook.com may refuse password sign-in for mail programs. Leave the server empty to use the one of the provider you chose.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "Name",
            ask: Ask::Text("Home"),
            needed: true,
        },
        Field {
            key: "provider",
            title: "Provider",
            ask: Ask::Pick(|| {
                PROVIDERS
                    .iter()
                    .map(|(id, name, _)| ((*id).to_owned(), (*name).to_owned()))
                    .collect()
            }),
            needed: false,
        },
        Field {
            key: "server",
            title: "Server",
            ask: Ask::Text("imap.example.com"),
            needed: false,
        },
        Field {
            key: "port",
            title: "Port",
            ask: Ask::Text("993"),
            needed: false,
        },
        Field {
            key: "user",
            title: "User name",
            ask: Ask::Text("you@example.com"),
            needed: true,
        },
        Field {
            key: "password",
            title: "App password",
            ask: Ask::Secret(""),
            needed: true,
        },
        Field {
            key: "folders",
            title: "Folders to count",
            ask: Ask::Lines("INBOX"),
            needed: false,
        },
        Field {
            key: "previews",
            title: "Show who wrote and the subject, not only counts",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &["mail"],
    check: |account| {
        let mut imap = signed_in(account)?;
        let mut unread = 0;
        for folder in folders(account) {
            unread += imap.unread(folder)?;
        }
        Ok(format!("Signed in. {unread} unread"))
    },
};

fn server(account: &Account) -> Result<(&str, u16), String> {
    let host = match account.text("server") {
        "" => PROVIDERS
            .iter()
            .find(|(id, ..)| *id == account.text("provider"))
            .map_or("", |(.., host)| *host),
        typed => typed,
    };
    if host.is_empty() {
        return Err("Choose a provider or fill in the server".to_owned());
    }
    let port = match account.text("port") {
        "" => 993,
        typed => typed.parse().map_err(|_| "The port is a number")?,
    };
    Ok((host, port))
}

fn folders(account: &Account) -> Vec<&str> {
    let listed = account.lines("folders");
    if listed.is_empty() {
        vec!["INBOX"]
    } else {
        listed.into_iter().take(FOLDERS).collect()
    }
}

fn signed_in(account: &Account) -> Result<Imap, String> {
    let (host, port) = server(account)?;
    let password = account
        .secret("password")
        .ok_or("Fill in the app password")?;
    let mut imap = Imap::connect(host, port)?;
    imap.log_in(account.text("user"), &password)?;
    Ok(imap)
}

fn date(text: &str) -> Option<String> {
    let mut parts = text.split_whitespace();
    let (day, time, zone) = (parts.next()?, parts.next()?, parts.next()?);
    let mut day = day.split('-');
    let number: u8 = day.next()?.trim().parse().ok()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|month| day.clone().next() == Some(month))?
        + 1;
    let year = day.nth(1)?;
    let (hours, minutes) = zone.split_at_checked(3)?;
    Some(format!(
        "{year}-{month:02}-{number:02}T{time}{hours}:{minutes}"
    ))
}

fn folder_news(imap: &mut Imap, folder: &str) -> Result<Vec<Value>, String> {
    imap.open(folder, false)?;
    let ids = imap.search("UNSEEN")?;
    let newest = &ids[ids.len().saturating_sub(NEWEST)..];
    if newest.is_empty() {
        return Ok(Vec::new());
    }
    Ok(imap
        .headers(newest)?
        .into_iter()
        .map(|(uid, at, head)| {
            let fields = mime::fields(&String::from_utf8_lossy(&head));
            json!({
                "uid": uid,
                "folder": folder,
                "from": mime::sender(mime::field(&fields, "from")),
                "subject": mime::header(mime::field(&fields, "subject")),
                "at": date(&at),
            })
        })
        .collect())
}

fn read_account(imap: &mut Imap, folders: &[&str], previews: bool) -> Result<Value, String> {
    let mut counts = Vec::new();
    let mut newest = Vec::new();
    let mut total = 0;
    for folder in folders {
        let unread = imap.unread(folder)?;
        total += unread;
        counts.push(json!({"name": folder, "unread": unread}));
        if previews && unread > 0 {
            newest.extend(folder_news(imap, folder)?);
        }
    }
    newest.sort_by(|a, b| b["at"].as_str().cmp(&a["at"].as_str()));
    newest.truncate(NEWEST);
    Ok(json!({"unread": total, "folders": counts, "newest": newest}))
}

pub struct Mail {
    config: Arc<Config>,
    refused: Mutex<HashMap<String, (String, String)>>,
    last: Mutex<HashMap<String, Value>>,
}

impl Mail {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            refused: Mutex::default(),
            last: Mutex::default(),
        }
    }

    pub fn state(&self) -> Value {
        let accounts = self.config.accounts("mail");
        if accounts.is_empty() {
            return json!({"state": "off"});
        }
        let found = accounts
            .iter()
            .map(|account| {
                let found = self.look(account);
                let mut last = self.last.lock().unwrap();
                let mut shown = match found {
                    Ok(found) => {
                        last.insert(account.id.clone(), found.clone());
                        found
                    }
                    Err(error) => {
                        let mut shown = last.get(&account.id).cloned().unwrap_or(json!({}));
                        shown["error"] = error.into();
                        shown
                    }
                };
                shown["id"] = account.id.clone().into();
                shown["name"] = account.text("name").into();
                shown["previews"] = account.on("previews").into();
                shown
            })
            .collect::<Vec<_>>();
        json!({"state": "ok", "accounts": found})
    }

    fn look(&self, account: &Account) -> Result<Value, String> {
        let signature = format!(
            "{:?} {} {:?}",
            server(account),
            account.text("user"),
            account.secret("password").map(|password| {
                ring::digest::digest(&ring::digest::SHA256, password.as_bytes())
                    .as_ref()
                    .to_vec()
            })
        );
        if let Some((known, why)) = self.refused.lock().unwrap().get(&account.id)
            && *known == signature
        {
            return Err(why.clone());
        }
        let mut imap = match signed_in(account) {
            Ok(imap) => imap,
            Err(why) => {
                if why.contains("did not accept") {
                    self.refused
                        .lock()
                        .unwrap()
                        .insert(account.id.clone(), (signature, why.clone()));
                }
                return Err(why);
            }
        };
        read_account(&mut imap, &folders(account), account.on("previews"))
    }

    fn chosen(&self, message: &Value) -> Result<(Account, String, u32), String> {
        let id = words(message, "id")?;
        let account = self
            .config
            .accounts("mail")
            .into_iter()
            .find(|account| account.id == id)
            .ok_or("That account is no longer set up")?;
        if !account.on("previews") {
            return Err("This account shows counts only. Change it in Slate on the PC".to_owned());
        }
        let folder = words(message, "folder")?.to_owned();
        if !folders(&account).contains(&folder.as_str()) {
            return Err("That folder is not watched".to_owned());
        }
        let uid = message["uid"]
            .as_u64()
            .and_then(|uid| u32::try_from(uid).ok())
            .ok_or("uid is needed")?;
        Ok((account, folder, uid))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let (account, folder, uid) = self.chosen(message)?;
        let mut imap = signed_in(&account)?;
        match message["act"].as_str().unwrap_or_default() {
            "mail.read" => imap
                .mark_read(&folder, uid)
                .map(|()| "Marked as read".into()),
            "mail.archive" => imap
                .put_away(&folder, uid, false)
                .map(|()| "Archived".into()),
            "mail.delete" => imap
                .put_away(&folder, uid, true)
                .map(|()| "Moved to the bin".into()),
            other => Err(format!("unknown mail action {other}")),
        }
    }

    pub fn text(&self, message: &Value) -> Result<Value, String> {
        let (account, folder, uid) = self.chosen(message)?;
        let mut imap = signed_in(&account)?;
        imap.open(&folder, false)?;
        let found = imap.whole(uid)?;
        Ok(json!({
            "text": found.text.chars().take(20_000).collect::<String>(),
            "files": found.files,
            "to": mime::header(mime::field(&found.fields, "to")),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::imap::fake;
    use super::*;

    #[test]
    fn a_date_becomes_one_the_tablet_reads() {
        assert_eq!(
            date("02-Jan-2026 10:00:00 +0130").unwrap(),
            "2026-01-02T10:00:00+01:30"
        );
        assert_eq!(
            date(" 2-Dec-2026 23:59:59 -0800").unwrap(),
            "2026-12-02T23:59:59-08:00"
        );
    }

    #[test]
    fn counts_only_fetches_no_headers() {
        let (mut imap, heard) = fake::server(|command| {
            let said = if command.starts_with("STATUS") {
                "* STATUS INBOX (UNSEEN 2)\r\n".to_owned()
            } else {
                String::new()
            };
            (said, "OK done")
        });
        let found = read_account(&mut imap, &["INBOX"], false).unwrap();
        assert_eq!(found["unread"], 2);
        assert_eq!(found["newest"], json!([]));
        assert_eq!(heard.lock().unwrap().len(), 1);
    }
}
