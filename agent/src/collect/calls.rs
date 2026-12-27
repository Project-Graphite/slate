mod leave;
mod words;

use crate::collect::audio;
use crate::collect::discord::Discord;
use crate::collect::openwindows::{self, Shown};
use crate::collect::privacy::{Camera, active, programs, streaming_now};
use crate::hub::Hub;
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Media::Audio::{
    EDataFlow, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

const DISCORD: &str = "discord";

struct Program {
    id: &'static str,
    name: &'static str,
    files: &'static [&'static str],
}

const fn program(id: &'static str, name: &'static str, files: &'static [&'static str]) -> Program {
    Program { id, name, files }
}

const PROGRAMS: [Program; 14] = [
    program(
        DISCORD,
        "Discord",
        &["discord.exe", "discordptb.exe", "discordcanary.exe"],
    ),
    program("teams", "Microsoft Teams", &["ms-teams.exe", "teams.exe"]),
    program("zoom", "Zoom", &["zoom.exe"]),
    program("slack", "Slack", &["slack.exe"]),
    program(
        "whatsapp",
        "WhatsApp",
        &["whatsapp.exe", "whatsapp.root.exe"],
    ),
    program("telegram", "Telegram", &["telegram.exe"]),
    program("signal", "Signal", &["signal.exe"]),
    program(
        "webex",
        "Webex",
        &["ciscocollabhost.exe", "webexhost.exe", "atmgr.exe"],
    ),
    program("viber", "Viber", &["viber.exe"]),
    program("line", "LINE", &["line.exe"]),
    program("wechat", "WeChat", &["wechat.exe", "weixin.exe"]),
    program("element", "Element", &["element.exe"]),
    program("mattermost", "Mattermost", &["mattermost.exe"]),
    program("ringcentral", "RingCentral", &["ringcentral.exe"]),
];

const BROWSERS: [(&str, &str); 11] = [
    ("chrome.exe", "Google Chrome"),
    ("msedge.exe", "Microsoft Edge"),
    ("firefox.exe", "Firefox"),
    ("brave.exe", "Brave"),
    ("opera.exe", "Opera"),
    ("vivaldi.exe", "Vivaldi"),
    ("arc.exe", "Arc"),
    ("zen.exe", "Zen"),
    ("librewolf.exe", "LibreWolf"),
    ("waterfox.exe", "Waterfox"),
    ("chromium.exe", "Chromium"),
];

struct Site {
    id: &'static str,
    name: &'static str,
    hosts: &'static [&'static str],
    starts: &'static [&'static str],
    has: &'static [&'static str],
}

const SITES: [Site; 11] = [
    Site {
        id: "meet",
        name: "Google Meet",
        hosts: &["meet.google.com"],
        starts: &["meet - ", "meet – ", "google meet"],
        has: &[],
    },
    Site {
        id: "teams",
        name: "Microsoft Teams",
        hosts: &[
            "teams.microsoft.com",
            "teams.live.com",
            "teams.cloud.microsoft",
        ],
        starts: &[],
        has: &["| microsoft teams"],
    },
    Site {
        id: "zoom",
        name: "Zoom",
        hosts: &["zoom.us", "zoom.com"],
        starts: &[],
        has: &["zoom meeting", "zoom webinar"],
    },
    Site {
        id: DISCORD,
        name: "Discord",
        hosts: &["discord.com"],
        starts: &["discord |"],
        has: &[],
    },
    Site {
        id: "slack",
        name: "Slack",
        hosts: &["slack.com"],
        starts: &[],
        has: &[" - slack"],
    },
    Site {
        id: "whatsapp",
        name: "WhatsApp",
        hosts: &["web.whatsapp.com"],
        starts: &["whatsapp"],
        has: &[],
    },
    Site {
        id: "telegram",
        name: "Telegram",
        hosts: &["web.telegram.org"],
        starts: &["telegram web"],
        has: &[],
    },
    Site {
        id: "webex",
        name: "Webex",
        hosts: &["webex.com"],
        starts: &[],
        has: &["webex"],
    },
    Site {
        id: "messenger",
        name: "Messenger",
        hosts: &["messenger.com", "facebook.com"],
        starts: &["messenger"],
        has: &[],
    },
    Site {
        id: "whereby",
        name: "Whereby",
        hosts: &["whereby.com"],
        starts: &[],
        has: &["whereby"],
    },
    Site {
        id: "jitsi",
        name: "Jitsi Meet",
        hosts: &["meet.jit.si"],
        starts: &[],
        has: &["jitsi meet"],
    },
];

impl Site {
    fn titled(&self, title: &str) -> bool {
        let title = title.to_lowercase();
        let page = title
            .trim_start_matches(|letter: char| "(•·●*) ".contains(letter) || letter.is_numeric());
        self.starts.iter().any(|start| page.starts_with(start))
            || self.has.iter().any(|part| page.contains(part))
    }

    fn at(address: &str) -> Option<&'static Site> {
        let host = address
            .split_once("://")
            .map_or(address, |(_, rest)| rest)
            .split(['/', '?', '#', ':'])
            .next()?
            .to_ascii_lowercase();
        SITES.iter().find(|site| {
            site.hosts.iter().any(|known| {
                host.strip_suffix(known)
                    .is_some_and(|front| front.is_empty() || front.ends_with('.'))
            })
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Call {
    id: &'static str,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<String>,
    sure: bool,
}

impl Call {
    fn files(&self) -> Vec<&'static str> {
        let program = PROGRAMS.iter().find(|program| program.id == self.id);
        program.map_or_else(|| vec![self.id], |program| program.files.to_vec())
    }

    fn in_browser(&self) -> bool {
        BROWSERS.iter().any(|(file, _)| *file == self.id)
    }
}

#[derive(Default)]
struct Seen {
    using: Vec<String>,
    sounding: Vec<String>,
    titles: Vec<(String, String)>,
    discord: Option<Option<String>>,
}

fn file(path: &str) -> String {
    path.rsplit('\\')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn any_of(files: &[&str], paths: &[String]) -> bool {
    paths
        .iter()
        .any(|path| files.contains(&file(path).as_str()))
}

fn site_in(browser: &str, titles: &[(String, String)]) -> Option<&'static Site> {
    let mut sites = SITES.iter().filter(|site| {
        titles
            .iter()
            .any(|(path, title)| file(path) == browser && site.titled(title))
    });
    sites.next().filter(|_| sites.next().is_none())
}

fn going_on(before: &[Call], seen: &Seen) -> Vec<Call> {
    let was = |id: &str| before.iter().find(|call| call.id == id);
    let mut calls = Vec::new();
    for Program { id, name, files } in &PROGRAMS {
        let told = seen.discord.as_ref().filter(|_| *id == DISCORD);
        let there = match told {
            Some(place) => place.is_some(),
            None => {
                any_of(files, &seen.using) || was(id).is_some() && any_of(files, &seen.sounding)
            }
        };
        if there {
            calls.push(Call {
                id,
                name: (*name).to_owned(),
                place: told.cloned().flatten(),
                sure: true,
            });
        }
    }
    for (browser, name) in &BROWSERS {
        let known = was(browser).filter(|call| call.sure);
        let site = site_in(browser, &seen.titles);
        if any_of(&[browser], &seen.using) {
            let page = known
                .map(|call| call.name.clone())
                .or_else(|| site.map(|site| site.name.to_owned()));
            calls.push(Call {
                id: browser,
                sure: page.is_some(),
                name: page.unwrap_or_else(|| (*name).to_owned()),
                place: None,
            });
        } else if let Some(call) = known
            && site.is_some_and(|site| site.name == call.name)
            && any_of(&[browser], &seen.sounding)
        {
            calls.push(call.clone());
        }
    }
    calls
}

fn chosen<'a>(calls: &'a [Call], wanted: Option<&str>) -> Result<&'a Call, String> {
    match (wanted, calls) {
        (Some(id), _) => calls
            .iter()
            .find(|call| call.id == id)
            .ok_or_else(|| "That call already ended".to_owned()),
        (None, []) => Err("No app is in a call".to_owned()),
        (None, [call]) => Ok(call),
        (None, calls) => Err(format!(
            "Calls are going on in {}. Choose which one to leave",
            calls
                .iter()
                .map(|call| call.name.as_str())
                .collect::<Vec<_>>()
                .join(" and ")
        )),
    }
}

fn heard(flow: EDataFlow) -> windows::core::Result<Vec<u32>> {
    let devices: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
    active(&devices, flow)
}

fn using() -> windows::core::Result<Vec<String>> {
    let mut processes = heard(eCapture)?;
    processes.extend(streaming_now());
    Ok(programs(&processes))
}

fn windows_of(files: &[&str]) -> Vec<Shown> {
    openwindows::of(|path| files.contains(&file(path).as_str()))
}

pub struct Calls {
    discord: Arc<Discord>,
    last: Mutex<Vec<Call>>,
}

impl Calls {
    pub fn new(discord: Arc<Discord>) -> Self {
        Self {
            discord,
            last: Mutex::default(),
        }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        audio::prepare();
        loop {
            hub.wait_watched("call");
            let camera = Camera::watch().ok();
            while hub.watched("call") {
                let interval = hub.wait_watched("call");
                match self.look() {
                    Ok(calls) => hub.publish("call", &json!(calls)),
                    Err(error) => crate::log::write(&format!("call: {}", error.message())),
                }
                hub.rest("call", interval.max(Duration::from_secs(1)));
            }
            drop(camera);
            self.last.lock().unwrap().clear();
        }
    }

    fn look(&self) -> windows::core::Result<Vec<Call>> {
        let mut last = self.last.lock().unwrap();
        let using = using()?;
        let browsers = BROWSERS
            .iter()
            .map(|(file, _)| *file)
            .filter(|browser| {
                any_of(&[browser], &using) || last.iter().any(|call| call.id == *browser)
            })
            .collect::<Vec<_>>();
        let calls = going_on(
            &last,
            &Seen {
                sounding: if last.is_empty() {
                    Vec::new()
                } else {
                    programs(&heard(eRender)?)
                },
                titles: if browsers.is_empty() {
                    Vec::new()
                } else {
                    windows_of(&browsers)
                        .into_iter()
                        .map(|shown| (shown.path, shown.title))
                        .collect()
                },
                using,
                discord: self.discord.call(),
            },
        );
        last.clone_from(&calls);
        Ok(calls)
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        match message["act"].as_str().unwrap_or_default() {
            "call.leave" => {
                audio::prepare();
                let calls = self.look().map_err(|error| error.message())?;
                let call = chosen(&calls, message["call"].as_str())?;
                if call.place.is_some() {
                    self.discord.act(&json!({"act": "discord.leave"}))
                } else {
                    leave::leave(call).map(Value::from)
                }
            }
            other => Err(format!("unknown call action {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(files: &[&str]) -> Vec<String> {
        files
            .iter()
            .map(|file| format!(r"C:\Program Files\Somewhere\{file}"))
            .collect()
    }

    fn titled(browser: &str, titles: &[&str]) -> Vec<(String, String)> {
        titles
            .iter()
            .map(|title| (paths(&[browser]).remove(0), (*title).to_owned()))
            .collect()
    }

    fn names(calls: &[Call]) -> Vec<(&str, bool)> {
        calls
            .iter()
            .map(|call| (call.name.as_str(), call.sure))
            .collect()
    }

    #[test]
    fn only_a_calling_app_that_uses_the_microphone_or_camera_is_in_a_call() {
        let quiet = going_on(&[], &Seen::default());
        assert!(quiet.is_empty());
        let calls = going_on(
            &[],
            &Seen {
                using: paths(&["obs64.exe", "Zoom.exe", "SteelSeriesSonar.exe"]),
                sounding: paths(&["slack.exe"]),
                ..Seen::default()
            },
        );
        assert_eq!(names(&calls), [("Zoom", true)]);
    }

    #[test]
    fn a_call_goes_on_while_its_app_is_muted_and_still_heard() {
        let calls = going_on(
            &[],
            &Seen {
                using: paths(&["ms-teams.exe"]),
                ..Seen::default()
            },
        );
        let muted = going_on(
            &calls,
            &Seen {
                sounding: paths(&["ms-teams.exe"]),
                ..Seen::default()
            },
        );
        assert_eq!(names(&muted), [("Microsoft Teams", true)]);
        assert!(going_on(&muted, &Seen::default()).is_empty());
    }

    #[test]
    fn discord_itself_is_believed_when_it_is_connected() {
        let seen = |discord| Seen {
            using: paths(&["discord.exe"]),
            discord,
            ..Seen::default()
        };
        let told = going_on(&[], &seen(Some(Some("General".to_owned()))));
        assert_eq!(told[0].place.as_deref(), Some("General"));
        assert!(going_on(&told, &seen(Some(None))).is_empty());
        let unknown = going_on(&[], &seen(None));
        assert_eq!(names(&unknown), [("Discord", true)]);
        assert_eq!(unknown[0].place, None);
    }

    #[test]
    fn a_browser_is_named_after_the_one_call_page_it_shows() {
        let seen = |titles: &[&str]| Seen {
            using: paths(&["chrome.exe"]),
            titles: titled("chrome.exe", titles),
            ..Seen::default()
        };
        let meet = going_on(&[], &seen(&["Meet - abc-defg-hij - Google Chrome", "News"]));
        assert_eq!(names(&meet), [("Google Meet", true)]);
        let elsewhere = going_on(&meet, &seen(&["News - Google Chrome"]));
        assert_eq!(names(&elsewhere), [("Google Meet", true)]);
        let unsure = going_on(&[], &seen(&["News - Google Chrome"]));
        assert_eq!(names(&unsure), [("Google Chrome", false)]);
        let two = going_on(
            &[],
            &seen(&[
                "Meet - abc-defg-hij - Google Chrome",
                "(2) WhatsApp - Google Chrome",
            ]),
        );
        assert_eq!(names(&two), [("Google Chrome", false)]);
    }

    #[test]
    fn a_muted_browser_call_lasts_while_its_page_shows_and_sounds() {
        let meet = [Call {
            id: "chrome.exe",
            name: "Google Meet".to_owned(),
            place: None,
            sure: true,
        }];
        let seen = |title: &str| Seen {
            sounding: paths(&["chrome.exe"]),
            titles: titled("chrome.exe", &[title]),
            ..Seen::default()
        };
        assert_eq!(going_on(&meet, &seen("Meet - abc")).len(), 1);
        assert!(going_on(&meet, &seen("A song - YouTube")).is_empty());
    }

    #[test]
    fn titles_and_addresses_lead_to_the_right_page() {
        let titled = |title: &str| {
            SITES
                .iter()
                .filter(|site| site.titled(title))
                .map(|site| site.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(titled("Meet – Weekly plan"), ["meet"]);
        assert_eq!(
            titled("Standup | Microsoft Teams - Microsoft Edge"),
            ["teams"]
        );
        assert_eq!(titled("• Discord | #general | Friends"), ["discord"]);
        assert_eq!(titled("(3) WhatsApp Business"), ["whatsapp"]);
        assert_eq!(titled("general (Channel) - Acme - Slack"), ["slack"]);
        assert!(titled("How to meet people - Google Search").is_empty());
        assert!(titled("Discordant notes").is_empty());
        let at = |address: &str| Site::at(address).map(|site| site.id);
        assert_eq!(
            at("https://meet.google.com/abc-defg-hij?pli=1"),
            Some("meet")
        );
        assert_eq!(at("https://us05web.zoom.us/wc/123/start"), Some("zoom"));
        assert_eq!(at("teams.live.com/v2/"), Some("teams"));
        assert_eq!(at("https://notzoom.us/"), None);
        assert_eq!(at("https://example.com/meet.google.com"), None);
        assert_eq!(at(""), None);
    }

    #[test]
    fn two_calls_are_never_guessed_between() {
        let calls = going_on(
            &[],
            &Seen {
                using: paths(&["zoom.exe", "slack.exe"]),
                ..Seen::default()
            },
        );
        assert_eq!(chosen(&calls, Some("slack")).unwrap().name, "Slack");
        assert!(chosen(&calls, Some("teams")).is_err());
        assert_eq!(
            chosen(&calls, None).unwrap_err(),
            "Calls are going on in Zoom and Slack. Choose which one to leave"
        );
        assert_eq!(chosen(&calls[..1], None).unwrap().id, "zoom");
        assert_eq!(chosen(&[], None).unwrap_err(), "No app is in a call");
    }

    #[test]
    #[ignore = "reads which apps of this PC use the microphone and make sound"]
    fn show_the_calls() {
        audio::prepare();
        println!("using {:?}", using().unwrap());
        println!("heard {:?}", programs(&heard(eRender).unwrap()));
        println!(
            "calls {:?}",
            going_on(
                &[],
                &Seen {
                    using: using().unwrap(),
                    ..Seen::default()
                }
            )
        );
    }
}
