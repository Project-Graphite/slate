mod callout;
mod commands;
mod desk;
pub mod displays;
mod jobs;
mod kinds;
mod presets;
mod process;
mod rules;
mod runner;
mod screentime;
mod winservices;
mod world;

use crate::actions::Actions;
use crate::collect::house;
use crate::collect::openwindows::{self, Spot};
use crate::config::{Command, Config};
use crate::icons;
use crate::mods::{CONTROL, Health, Mod, PC};
use crate::registry::Registry;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

pub use commands::{clean, output, run as run_command};
pub use rules::{Condition, Rule, Step};
#[cfg(test)]
pub use rules::{Engine, Event};
pub use runner::{allowed, ask, attempt, perform, run, track, trouble};
#[cfg(test)]
pub use world::World;
pub use world::{clock, epoch_ms, in_use};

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
    time: screentime::Timing,
    day: u32,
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
        .map_err(|error| format!("The settings were not saved: {error}"))?;
    Ok(said)
}

fn layout(config: &Config, message: &Value) -> Result<Value, String> {
    let name = message["name"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or("Give the layout a name")?
        .to_owned();
    let saved = || {
        config
            .read(|settings| {
                settings
                    .routines
                    .layouts
                    .iter()
                    .find(|layout| layout.name == name)
                    .cloned()
            })
            .ok_or_else(|| format!("There is no layout called {name}"))
    };
    let said = match message["act"].as_str().unwrap_or_default() {
        "layout.save" => {
            let windows = openwindows::arrangement();
            change(config, &mut |kept| {
                kept.layouts.retain(|layout| layout.name != name);
                kept.layouts.push(Arrangement {
                    name: name.clone(),
                    windows: windows.clone(),
                });
                Ok(format!("{name} keeps {} windows", windows.len()))
            })?
        }
        "layout.apply" => openwindows::arrange(&saved()?.windows)?,
        "layout.remove" => {
            saved()?;
            change(config, &mut |kept| {
                kept.layouts.retain(|layout| layout.name != name);
                Ok(format!("{name} is removed"))
            })?
        }
        other => return Err(format!("unknown layout action {other}")),
    };
    Ok(said.into())
}

fn profiles(config: &Config) -> Value {
    json!({
        "layouts": config.read(|settings| {
            settings
                .routines
                .layouts
                .iter()
                .map(|layout| json!({"name": layout.name, "windows": layout.windows.len()}))
                .collect::<Vec<_>>()
        }),
        "displays": displays::state(config),
        "trial": displays::trial(),
        "plans": desk::plans(),
        "desktop": desk::desktops().map(|(at, count)| json!({"at": at, "count": count})),
    })
}

fn jobs_state(config: &Config) -> Value {
    json!({
        "jobs": jobs::JOBS.state(config),
        "services": winservices::states(config),
        "projects": jobs::projects(config),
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
    for job in config.accounts(jobs::JOB.id) {
        let name = job.text("name");
        let verb = if job.text("kind") == "server" {
            "Server"
        } else {
            "Run"
        };
        all.push(choice(
            "Jobs",
            format!("{verb} {name}"),
            "play",
            "job.toggle",
            json!({"name": name}),
        ));
        if job.text("kind") == "server" {
            all.push(choice(
                "Jobs",
                format!("Restart {name}"),
                "refresh",
                "job.restart",
                json!({"name": name}),
            ));
            all.push(choice(
                "Jobs",
                format!("Open {name}"),
                "link",
                "job.open",
                json!({"name": name}),
            ));
        }
    }
    for service in winservices::states(config) {
        let name = service["name"].as_str().unwrap_or_default();
        all.push(choice(
            "Windows services",
            name.to_owned(),
            "power",
            "winservice.toggle",
            json!({"name": name}),
        ));
    }
    for project in config.accounts(jobs::PROJECT.id) {
        let name = project.text("name");
        all.push(choice(
            "Projects",
            format!("Open {name}"),
            "folder",
            "project.open",
            json!({"name": name}),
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

static MODS: [Mod; 5] = [
    Mod::new(
        CONTROL,
        "rules",
        "Routines",
        "When this happens on the PC, do that",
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
        "jobs",
        "Jobs",
        "Builds, servers, Windows services and projects",
        icons::FOLDER,
        &["jobs"],
        &["job", "winservice", "project"],
    )
    .services(&["job", "project", "winservice"])
    .needing(3),
    Mod::new(
        CONTROL,
        "profiles",
        "Screens, layouts and desktops",
        "Window layouts, screen profiles, power plans and virtual desktops",
        icons::MONITOR,
        &["profiles"],
        &["layout", "display", "powerplan", "desktop"],
    ),
    Mod::new(
        PC,
        "screentime",
        "Computer time",
        "How long you used each app, once you switch it on",
        icons::CLOCK,
        &["screentime"],
        &["screentime"],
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

pub fn wake() {
    runner::wake();
    screentime::restart();
}

pub fn wake_rules() {
    runner::wake();
}

pub fn register(registry: &mut Registry) {
    MODS.iter().for_each(|one| registry.integration(one));
    registry.service(&jobs::JOB);
    registry.service(&jobs::PROJECT);
    registry.service(&winservices::SERVICE);
    registry.service(&callout::SERVICE);
    house::listen(wake_rules);
    let kept = registry.config.clone();
    registry.family("callout", &[], move |message| callout::act(&kept, message));
    let hub = registry.hub.clone();
    hub.know("rules");
    let shared = registry.config.clone();
    let config = || shared.clone();

    let kept = config();
    registry.family("rules", &[], move |message| runner::act(&kept, message));
    let kept = config();
    registry.family("job", &["jobs"], move |message| jobs::act(&kept, message));
    let kept = config();
    registry.family("winservice", &["jobs"], move |message| {
        winservices::act(&kept, message)
    });
    let kept = config();
    registry.family("project", &[], move |message| {
        jobs::open_project(&kept, message)
    });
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
    registry.family("screentime", &["screentime"], move |message| {
        screentime::act(&kept, message)
    });
    let kept = config();
    registry.family("routine", &[], move |message| {
        match message["act"].as_str().unwrap_or_default() {
            "routine.choices" => Ok(choices(&kept)),
            "routine.state" => {
                Ok(json!({"profiles": profiles(&kept), "time": screentime::state(&kept)}))
            }
            "routine.run" if !kept.allows("commands") => {
                Err("Your commands are switched off in Slate on the PC".to_owned())
            }
            "routine.run" => {
                let name = message["name"].as_str().ok_or("routine.run needs name")?;
                let command: Command =
                    kept.read(|settings| settings.commands.get(name).cloned())
                        .ok_or_else(|| format!("“{name}” is not in the PC's config.json"))?;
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
    registry.topic("jobs", move |hub| {
        hub.collect("jobs", Duration::from_secs(1), move || {
            Some(jobs_state(&kept))
        })
    });
    let kept = config();
    registry.topic("profiles", move |hub| {
        hub.collect("profiles", Duration::from_secs(1), move || {
            Some(profiles(&kept))
        })
    });
    let kept = config();
    registry.topic("screentime", move |hub| {
        hub.collect("screentime", Duration::from_secs(30), move || {
            Some(screentime::state(&kept))
        })
    });
    let kept = config();
    registry.always("computer time", move |hub| screentime::run(&kept, &hub));
}
