mod callout;
mod commands;
mod desk;
pub mod displays;
mod kinds;
mod presets;
mod process;
mod rules;
mod runner;
mod world;

use crate::actions::Actions;
use crate::apps;
use crate::collect::openwindows::{self, Spot};
use crate::config::{Command, Config};
use crate::icons;
use crate::mods::{CONTROL, Health, Mod};
use crate::registry::Registry;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

pub use commands::{clean, output, run as run_command};
pub use process::Tree;
pub use rules::{Condition, Rule, Step, staying};
#[cfg(test)]
pub use rules::{Engine, Event};
pub use runner::{allowed, ask, attempt, perform, run, track, trouble};
#[cfg(test)]
pub use world::World;
pub use world::{clock, epoch_ms, idle_ms, in_use};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Arrangement {
    name: String,
    windows: Vec<Spot>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    rules: Vec<rules::Rule>,
    layouts: Vec<Arrangement>,
    displays: Vec<displays::Screens>,
    renamed: BTreeMap<String, String>,
    day: u32,
}

impl Kept {
    pub fn forget_removed(&mut self) {
        self.rules.retain_mut(Rule::stays);
    }

    fn now_called<'a>(&'a self, family: &str, name: &'a str) -> &'a str {
        let names = |one: &str| one.eq_ignore_ascii_case(name);
        let taken = match family {
            "layout" => self.layouts.iter().any(|one| names(&one.name)),
            _ => self.displays.iter().any(|one| names(&one.name)),
        };
        self.renamed
            .get(&former(family, name))
            .filter(|_| !taken)
            .map_or(name, String::as_str)
    }

    fn forget(&mut self, family: &str, name: &str) {
        let family = former(family, "");
        self.renamed
            .retain(|one, now| now.as_str() != name || !one.starts_with(&family));
    }
}

fn former(family: &str, name: &str) -> String {
    format!("{family}:{}", name.to_lowercase())
}

fn rename(
    config: &Config,
    family: &str,
    from: &str,
    to: &Value,
    names: impl Fn(&mut Kept) -> Vec<&mut String>,
) -> Result<String, String> {
    let to = to
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or("Give it a name")?;
    change(config, &mut |kept| {
        let mut all = names(kept);
        if all
            .iter()
            .any(|name| name.as_str() != from && name.eq_ignore_ascii_case(to))
        {
            return Err(format!("There is one called {to} already"));
        }
        for name in all.iter_mut().filter(|name| name.as_str() == from) {
            to.clone_into(name);
        }
        let group = former(family, "");
        for (one, now) in &mut kept.renamed {
            if one.starts_with(&group) && now.as_str() == from {
                to.clone_into(now);
            }
        }
        kept.renamed.insert(former(family, from), to.to_owned());
        kept.renamed.remove(&former(family, to));
        Ok(format!("{from} is now called {to}"))
    })
}

pub fn fresh() -> String {
    crate::server::random::<6>()
        .map(|bytes| crate::server::hex(&bytes))
        .expect("Windows gives random bytes")
}

fn change(
    config: &Config,
    edit: &mut dyn FnMut(&mut Kept) -> Result<String, String>,
) -> Result<String, String> {
    let mut draft = config.read(|settings| settings.routines.clone());
    let said = edit(&mut draft)?;
    config
        .update(|settings| settings.routines = draft)
        .map_err(|error| format!("Settings not saved: {error}"))?;
    Ok(said)
}

fn free<'a>(wanted: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    let mut name = wanted.to_owned();
    let mut number = 1;
    while taken.clone().any(|one| one.eq_ignore_ascii_case(&name)) {
        number += 1;
        name = format!("{wanted} {number}");
    }
    name
}

fn keep(config: &Config, windows: &[Spot]) -> Result<Value, String> {
    if windows.is_empty() {
        return Err("No windows are open on the PC".to_owned());
    }
    let wanted = openwindows::called(windows);
    change(config, &mut |kept| {
        let name = free(&wanted, kept.layouts.iter().map(|one| one.name.as_str()));
        kept.layouts.push(Arrangement {
            name: name.clone(),
            windows: windows.to_vec(),
        });
        Ok(format!("Saved as {name}"))
    })
    .map(Value::from)
}

fn layout(config: &Config, message: &Value) -> Result<Value, String> {
    if message["act"] == "layout.keep" {
        return keep(config, &openwindows::arrangement());
    }
    let name = message["name"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or("Give the window layout a name")?
        .to_owned();
    let at = |layouts: &[Arrangement]| {
        super::named(layouts.iter().map(|layout| layout.name.as_str()), &name)
    };
    let saved = || {
        config
            .read(|settings| {
                let layouts = &settings.routines.layouts;
                let name = settings.routines.now_called("layout", &name);
                super::named(layouts.iter().map(|layout| layout.name.as_str()), name)
                    .map(|at| layouts[at].clone())
            })
            .ok_or_else(|| format!("There is no window layout called {name}"))
    };
    let said = match message["act"].as_str().unwrap_or_default() {
        "layout.save" => {
            let windows = openwindows::arrangement();
            change(config, &mut |kept| {
                let made = Arrangement {
                    name: name.clone(),
                    windows: windows.clone(),
                };
                match at(&kept.layouts) {
                    Some(at) => kept.layouts[at] = made,
                    None => kept.layouts.push(made),
                }
                Ok(format!("{name} keeps {} windows", windows.len()))
            })?
        }
        "layout.apply" => openwindows::arrange(&saved()?.windows)?,
        "layout.rename" => rename(config, "layout", &saved()?.name, &message["to"], |kept| {
            kept.layouts.iter_mut().map(|one| &mut one.name).collect()
        })?,
        "layout.remove" => {
            let name = saved()?.name;
            change(config, &mut |kept| {
                kept.layouts.retain(|layout| layout.name != name);
                kept.forget("layout", &name);
                Ok(format!("{name} is removed"))
            })?
        }
        other => return Err(format!("unknown layout action {other}")),
    };
    Ok(said.into())
}

fn drawn(spots: &[Spot], from: &[Option<usize>]) -> Vec<Value> {
    spots
        .iter()
        .zip(from)
        .map(|(spot, from)| {
            json!({
                "app": apps::title(&spot.path),
                "screen": spot.screen,
                "part": spot.part,
                "minimised": spot.minimised,
                "maximised": spot.maximised,
                "from": from,
            })
        })
        .collect()
}

fn profiles(config: &Config) -> Value {
    let now = openwindows::arrangement();
    let here = (0..now.len()).map(Some).collect::<Vec<_>>();
    json!({
        "areas": openwindows::areas(),
        "now": drawn(&now, &here),
        "layouts": config.read(|settings| {
            settings
                .routines
                .layouts
                .iter()
                .map(|layout| {
                    json!({
                        "name": layout.name,
                        "windows": layout.windows.len(),
                        "places": drawn(&layout.windows, &openwindows::coming_from(&layout.windows, &now)),
                    })
                })
                .collect::<Vec<_>>()
        }),
        "displays": displays::state(config),
        "trial": displays::trial(),
        "plans": desk::plans(),
        "desktop": desk::desktops().map(|(at, count)| json!({"at": at, "count": count})),
    })
}

fn choice(group: &str, label: String, icon: &str, act: &str, with: Value) -> Value {
    json!({"group": group, "label": label, "icon": icon, "act": act, "with": with})
}

fn choices(config: &Config) -> Value {
    let mut all = Vec::new();
    let (commands, kept) =
        config.read(|settings| (settings.commands.clone(), settings.routines.clone()));
    for (name, command) in &commands {
        let icon = if command.confirm { "lock" } else { "keyboard" };
        all.push(choice(
            "Your commands",
            name.clone(),
            icon,
            if command.range.is_some() {
                "routine.range"
            } else {
                "command"
            },
            json!({"name": name, "confirm": command.confirm}),
        ));
    }
    for rule in kept.rules.iter().filter(|rule| rule.when.is_none()) {
        all.push(choice(
            "Profiles",
            rule.name.clone(),
            "sparkle",
            "rules.toggle",
            json!({"name": rule.name}),
        ));
    }
    for account in config.accounts(callout::SERVICE.id) {
        all.push(choice(
            "Web addresses",
            format!("Call {}", account.text("name")),
            "link",
            "callout.send",
            json!({"id": account.id}),
        ));
    }
    for layout in &kept.layouts {
        all.push(choice(
            "Window layouts",
            layout.name.clone(),
            "windows",
            "layout.apply",
            json!({"name": layout.name}),
        ));
    }
    for screens in &kept.displays {
        all.push(choice(
            "Screen profiles",
            screens.name.clone(),
            "monitor",
            "display.apply",
            json!({"name": screens.name}),
        ));
    }
    for plan in desk::plans() {
        let name = plan["name"].as_str().unwrap_or_default();
        all.push(choice(
            "Power plans",
            name.to_owned(),
            "bolt",
            "powerplan.set",
            json!({"name": name}),
        ));
    }
    all.into()
}

static MODS: [Mod; 3] = [
    Mod::new(
        CONTROL,
        "rules",
        "Routines",
        "Run actions when something happens on the PC",
        icons::REFRESH,
        &["rules"],
        &["rules", "callout"],
    )
    .services(&["callout"]),
    Mod::new(
        CONTROL,
        "commands",
        "Your commands",
        "The programs and scripts listed under Commands",
        icons::KEYBOARD,
        &["outputs"],
        &["command"],
    )
    .checked(commands_health),
    Mod::new(
        CONTROL,
        "profiles",
        "Window layouts",
        "Restore window layouts and switch screen profiles, power plans and desktops",
        icons::MONITOR,
        &["profiles"],
        &["layout", "display", "powerplan", "desktop"],
    ),
];

fn commands_health(actions: &Actions) -> Health {
    match actions.config().read(|settings| settings.commands.len()) {
        0 => Health::Setup("No commands yet".to_owned()),
        1 => Health::Ready("1 command".to_owned()),
        count => Health::Ready(format!("{count} commands")),
    }
}

pub fn rule_values(topics: &[&str]) -> Vec<&'static str> {
    kinds::KINDS
        .iter()
        .filter(|kind| kind.topics.iter().any(|topic| topics.contains(topic)))
        .map(|kind| kind.title)
        .collect()
}

pub fn wake_rules() {
    runner::wake();
}

pub fn register(registry: &mut Registry) {
    MODS.iter().for_each(|one| registry.integration(one));
    registry.service(&callout::SERVICE);
    let kept = registry.config.clone();
    registry.family("callout", &[], move |message| callout::act(&kept, message));
    let hub = registry.hub.clone();
    hub.know("rules");
    let shared = registry.config.clone();
    let config = || shared.clone();

    let kept = config();
    registry.family("rules", &[], move |message| runner::act(&kept, message));
    let kept = config();
    registry.family("layout", &["profiles"], move |message| {
        layout(&kept, message)
    });
    let kept = config();
    registry.family("display", &["profiles"], move |message| {
        displays::act(&kept, message)
    });
    registry.family("powerplan", &["profiles"], |message| {
        desk::set_plan(message)
    });
    registry.family("desktop", &["profiles"], desk::go);
    let kept = config();
    registry.family("routine", &[], move |message| {
        match message["act"].as_str().unwrap_or_default() {
            "routine.choices" => Ok(choices(&kept)),
            "routine.state" => Ok(json!({"profiles": profiles(&kept)})),
            "routine.run" if !kept.allows("commands") => {
                Err("Your commands are switched off in Slate on the PC".to_owned())
            }
            "routine.run" => {
                let name = message["name"].as_str().ok_or("routine.run needs name")?;
                let command: Command =
                    kept.read(|settings| settings.commands.get(name).cloned())
                        .ok_or_else(|| format!("“{name}” is not in the PC's config.json"))?;
                if let Some(on) = message["on"].as_bool()
                    && commands::already(&command, on)
                {
                    let word = if on { "on" } else { "off" };
                    return Ok(format!("{name} is already {word}").into());
                }
                commands::run(name, &command, message["value"].as_f64()).map(Value::from)
            }
            other => Err(format!("unknown routine action {other}")),
        }
    });

    let kept = config();
    registry.topic("outputs", move |hub| {
        hub.collect("outputs", Duration::from_secs(1), move || {
            Some(commands::state(&kept))
        })
    });
    let kept = config();
    registry.topic("profiles", move |hub| {
        hub.collect("profiles", Duration::from_secs(1), move || {
            Some(profiles(&kept))
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_is_found_by_its_name_in_any_case() {
        let folder = std::env::temp_dir().join(format!("slate-layout-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        config
            .update(|settings| {
                settings.routines.layouts.push(Arrangement {
                    name: "Work".to_owned(),
                    windows: Vec::new(),
                });
            })
            .unwrap();
        let remove = json!({"act": "layout.remove", "name": "work"});
        assert_eq!(layout(&config, &remove).unwrap(), "Work is removed");
        assert!(layout(&config, &remove).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn spot(path: &str, part: [f64; 4], maximised: bool) -> Spot {
        Spot {
            path: path.to_owned(),
            title: String::new(),
            screen: 0,
            part,
            minimised: false,
            maximised,
        }
    }

    fn sent(config: &Config, act: &str, name: &str, to: &str) -> Result<Value, String> {
        layout(config, &json!({"act": act, "name": name, "to": to}))
    }

    #[test]
    fn windows_are_kept_with_one_tap_and_named_after_what_is_open() {
        let folder = std::env::temp_dir().join(format!("slate-keep-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        let windows = [
            spot("Z:\\none\\editor.exe", [0.0, 0.0, 0.7, 1.0], false),
            spot("Z:\\none\\chat.exe", [0.7, 0.0, 0.3, 1.0], false),
        ];
        assert!(keep(&config, &[]).is_err());
        assert_eq!(keep(&config, &windows).unwrap(), "Saved as Editor and Chat");
        assert_eq!(
            keep(&config, &windows).unwrap(),
            "Saved as Editor and Chat 2"
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_renamed_layout_is_still_found_by_the_keys_and_rules_that_knew_it() {
        let folder = std::env::temp_dir().join(format!("slate-rename-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        config
            .update(|settings| {
                for name in ["Work", "Home"] {
                    settings.routines.layouts.push(Arrangement {
                        name: name.to_owned(),
                        windows: Vec::new(),
                    });
                }
            })
            .unwrap();
        assert!(sent(&config, "layout.rename", "Work", " ").is_err());
        assert!(sent(&config, "layout.rename", "Work", "home").is_err());
        sent(&config, "layout.rename", "Work", "Desk").unwrap();
        sent(&config, "layout.rename", "work", "Office").unwrap();
        let called = |name: &str| {
            config.read(|settings| settings.routines.now_called("layout", name).to_owned())
        };
        assert_eq!(called("WORK"), "Office");
        assert_eq!(called("desk"), "Office");
        assert_eq!(called("Home"), "Home");
        assert_eq!(
            config.read(|settings| settings.routines.now_called("display", "Work").to_owned()),
            "Work"
        );
        assert_eq!(
            sent(&config, "layout.remove", "Work", "").unwrap(),
            "Office is removed"
        );
        assert_eq!(called("Work"), "Work");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
