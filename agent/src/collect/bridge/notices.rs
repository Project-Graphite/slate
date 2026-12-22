use super::codes;
use crate::actions::Actions;
use crate::apps;
use crate::collect::audio::prepare;
use crate::config::Config;
use crate::icons;
use crate::mods::{Health, Mod, PC};
use crate::registry::Registry;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

const SHOWN: usize = 40;
const LONGEST: usize = 500;
const FILETIME_TO_UNIX_MS: i64 = 11_644_473_600_000;
const REFUSED: &str = "Windows does not let Slate read notifications. Turn it on in Windows Settings, Privacy and security, Notifications";

pub static NOTICES: Service = Service {
    id: "notices",
    name: "PC notifications",
    about: "What Windows apps tell you, on the tablet",
    group: "Tablet and PC",
    help: "Slate reads the notifications Windows keeps and shows them on paired tablets. Nothing is stored or logged.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "on",
            title: "Show this PC's notifications on tablets",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "titles",
            title: "Titles only",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "skip",
            title: "Apps to leave out",
            ask: Ask::Lines("One app name on each line"),
            needed: false,
        },
    ],
    topics: &["notices"],
    check,
};

struct Notice {
    id: u32,
    app: String,
    app_id: String,
    title: String,
    text: String,
    at: i64,
}

fn failed(error: windows::core::Error) -> String {
    format!("Windows did not answer: {}", error.message())
}

fn listener() -> Result<UserNotificationListener, String> {
    prepare();
    let listener = UserNotificationListener::Current().map_err(failed)?;
    let mut status = listener.GetAccessStatus().map_err(failed)?;
    if status == UserNotificationListenerAccessStatus::Unspecified {
        status = listener
            .RequestAccessAsync()
            .and_then(|asked| asked.join())
            .map_err(failed)?;
    }
    if status == UserNotificationListenerAccessStatus::Allowed {
        Ok(listener)
    } else {
        Err(REFUSED.to_owned())
    }
}

fn check(account: &Account) -> Result<String, String> {
    if !account.on("on") {
        return Ok("Off".to_owned());
    }
    let count = read(&listener()?)?.len();
    Ok(format!("Slate can read notifications, {count} are waiting"))
}

fn waiting(listener: &UserNotificationListener) -> windows::core::Result<Vec<UserNotification>> {
    Ok(listener
        .GetNotificationsAsync(NotificationKinds::Toast)?
        .join()?
        .into_iter()
        .collect())
}

fn parsed(notification: &UserNotification) -> windows::core::Result<Notice> {
    let app = notification.AppInfo()?;
    let mut lines = Vec::new();
    let binding = notification
        .Notification()?
        .Visual()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?);
    if let Ok(binding) = binding {
        for element in binding.GetTextElements()? {
            lines.push(element.Text()?.to_string());
        }
    }
    let mut lines = lines.into_iter();
    Ok(Notice {
        id: notification.Id()?,
        app: app.DisplayInfo()?.DisplayName()?.to_string(),
        app_id: app.AppUserModelId()?.to_string(),
        title: lines.next().unwrap_or_default(),
        text: lines.collect::<Vec<_>>().join("\n"),
        at: notification.CreationTime()?.UniversalTime / 10_000 - FILETIME_TO_UNIX_MS,
    })
}

fn read(listener: &UserNotificationListener) -> Result<Vec<Notice>, String> {
    Ok(waiting(listener)
        .map_err(failed)?
        .iter()
        .filter_map(|notification| parsed(notification).ok())
        .collect())
}

fn cut(text: &str) -> String {
    text.chars().take(LONGEST).collect()
}

fn shown(mut notices: Vec<Notice>, skip: &[&str], titles_only: bool) -> Value {
    notices.retain(|notice| !skip.iter().any(|app| app.eq_ignore_ascii_case(&notice.app)));
    notices.sort_by_key(|notice| std::cmp::Reverse((notice.at, notice.id)));
    notices
        .iter()
        .take(SHOWN)
        .map(|notice| {
            let text = if titles_only {
                ""
            } else {
                notice.text.as_str()
            };
            json!({
                "id": notice.id,
                "app": notice.app,
                "appId": notice.app_id,
                "title": cut(&notice.title),
                "text": cut(text),
                "at": notice.at,
                "code": codes::find(&notice.title, text),
            })
        })
        .collect()
}

fn state(config: &Config) -> Value {
    let Some(account) = config
        .account(NOTICES.id)
        .filter(|account| account.on("on"))
    else {
        return json!({"on": false});
    };
    match listener().and_then(|listener| read(&listener)) {
        Ok(notices) => json!({
            "on": true,
            "items": shown(notices, &account.lines("skip"), account.on("titles")),
            "skipped": account.lines("skip"),
        }),
        Err(why) => json!({"on": true, "why": why}),
    }
}

fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let action = message["act"].as_str().unwrap_or_default();
    let account = config
        .account(NOTICES.id)
        .filter(|account| account.on("on"))
        .ok_or("PC notifications are off. Turn them on in Slate on the PC, under Connections")?;
    let id = || {
        message["id"]
            .as_u64()
            .and_then(|id| u32::try_from(id).ok())
            .ok_or_else(|| format!("{action} needs a notification"))
    };
    let app = || {
        message["app"]
            .as_str()
            .map(str::trim)
            .filter(|app| !app.is_empty() && !app.contains('\n'))
            .ok_or_else(|| format!("{action} needs an app"))
    };
    let said = match action {
        "notices.dismiss" => {
            let listener = listener()?;
            let id = id()?;
            listener.RemoveNotification(id).map_err(failed)?;
            if read(&listener)?.iter().any(|notice| notice.id == id) {
                return Err("Windows kept the notification".to_owned());
            }
            "Dismissed on the PC".to_owned()
        }
        "notices.clear" => {
            let listener = listener()?;
            let skip = account.lines("skip");
            for notice in read(&listener)? {
                if !skip.iter().any(|app| app.eq_ignore_ascii_case(&notice.app)) {
                    listener.RemoveNotification(notice.id).map_err(failed)?;
                }
            }
            "Cleared on the PC".to_owned()
        }
        "notices.open" => {
            let id = id()?;
            let notice = read(&listener()?)?
                .into_iter()
                .find(|notice| notice.id == id)
                .ok_or("That notification is gone")?;
            apps::open(&notice.app_id)?
        }
        "notices.mute" | "notices.unmute" => {
            let app = app()?;
            let mut skip = account.lines("skip");
            skip.retain(|known| !known.eq_ignore_ascii_case(app));
            if action == "notices.mute" {
                skip.push(app);
            }
            config.remember(&account, "skip", &skip.join("\n"))?;
            if action == "notices.mute" {
                format!("{app} is left out from now on")
            } else {
                format!("{app} is shown again")
            }
        }
        _ => return Err(format!("unknown notification action {action}")),
    };
    Ok(said.into())
}

fn health(actions: &Actions) -> Health {
    if actions
        .config()
        .account(NOTICES.id)
        .is_some_and(|account| account.on("on"))
    {
        Health::Ready("Shown on your devices".to_owned())
    } else {
        Health::Setup("Not set up".to_owned())
    }
}

static MOD: Mod = Mod::new(
    PC,
    "notices",
    "PC notifications",
    "What the apps on this PC tell you, on the tablet",
    icons::BELL,
    &["notices"],
    &["notices"],
)
.services(&["notices"])
.checked(health);

pub fn register(registry: &mut Registry) {
    registry.service(&NOTICES);
    registry.integration(&MOD);
    let config: Arc<Config> = registry.config.clone();
    registry.topic("notices", move |hub| {
        hub.collect("notices", Duration::from_secs(2), move || {
            Some(state(&config))
        })
    });
    let config = registry.config.clone();
    registry.family("notices", &["notices"], move |message| {
        act(&config, message)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: u32, app: &str, at: i64) -> Notice {
        Notice {
            id,
            app: app.to_owned(),
            app_id: format!("{app}.id"),
            title: "Sign in".to_owned(),
            text: "Your code is 482913".to_owned(),
            at,
        }
    }

    #[test]
    fn newest_first_without_left_out_apps() {
        let list = vec![
            notice(1, "Mail", 5),
            notice(2, "Chat", 9),
            notice(3, "Game", 7),
        ];
        let shown = shown(list, &["game"], false);
        assert_eq!(shown[0]["app"], "Chat");
        assert_eq!(shown[1]["app"], "Mail");
        assert_eq!(shown.as_array().unwrap().len(), 2);
        assert_eq!(shown[0]["code"], "482913");
    }

    #[test]
    fn titles_only_gives_away_no_text_and_no_code_from_it() {
        let shown = shown(vec![notice(1, "Mail", 5)], &[], true);
        assert_eq!(shown[0]["text"], "");
        assert!(shown[0]["code"].is_null());
        assert_eq!(shown[0]["title"], "Sign in");
    }

    #[test]
    fn nothing_is_read_or_changed_while_off() {
        let folder = std::env::temp_dir().join(format!("slate-notices-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        assert_eq!(state(&config), json!({"on": false}));
        assert!(act(&config, &json!({"act": "notices.clear"})).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    #[ignore = "reads this PC's notifications and shows only how many"]
    fn count_the_waiting_notifications() {
        println!("{}", read(&listener().unwrap()).unwrap().len());
    }
}
