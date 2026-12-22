use crate::collect::assistants::approvals;
use crate::collect::bridge::{updates, usb};
use crate::collect::sensors::helper;
use crate::collect::{calendar, discord, looks, routines, shadowplay, weather};
use crate::config::Command;
use crate::local::{BEACON, LATTICE};
use crate::server::{Server, computer_name};
use crate::{actions, apps, credentials, tray};
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::time::Duration;

pub fn state(server: &Server) -> Value {
    let connected = server.hub.devices();
    let (devices, weather, commands, quiet) = server.config.read(|settings| {
        (
            settings.devices.clone(),
            settings.weather.clone(),
            settings.commands.clone(),
            settings.quiet,
        )
    });
    let asking = server.window.state.lock().unwrap().pairing.clone();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "computer": computer_name(),
        "startup": tray::starts_with_windows(),
        "notify": !quiet,
        "weather": weather,
        "commands": commands,
        "services": server.actions.services.state(&server.config),
        "features": server.actions.features.state(),
        "tablets": devices
            .iter()
            .map(|device| json!({"id": device.id, "name": device.name, "access": device.access, "connected": connected.contains(&device.id)}))
            .collect::<Vec<_>>(),
        "pairing": {
            "seconds": server.pairing_left(),
            "name": asking.as_ref().map(|asking| &asking.0),
            "code": asking.as_ref().map(|asking| &asking.1),
        },
        "done": server.window.state.lock().unwrap().done.clone(),
        "usb": usb::state(&server.config),
        "update": updates::state(),
        "rules": server.hub.last("rules"),
        "sensors": {"on": helper::installed(), "driver": helper::driver()},
    })
}

pub fn act(server: &Server, body: &Value) -> Result<Value, String> {
    let text = |key: &str| {
        body[key]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| format!("Fill in the {key}"))
    };
    let save = |change: &dyn Fn(&mut crate::config::Settings)| {
        server
            .config
            .update(change)
            .map_err(|error| format!("The settings were not saved: {error}"))
    };
    let said = match body["do"].as_str().unwrap_or_default() {
        "connections" => return Ok(connections(server)),
        "webhooks.show" | "webhooks.token" | "webhooks.folder" | "pushed.remove" => {
            return crate::collect::web::window(server, body);
        }
        "apps" => return apps::list().map_err(|error| error.message()),
        "places" => return weather::search(text("query")?),
        request if request.starts_with("look.") => {
            let mut wanted = body.clone();
            wanted["act"] = request.into();
            return looks::act(&wanted);
        }
        "place" => {
            let said = weather::choose(&server.config, body)?;
            server.hub.poke("weather");
            said
        }
        "pair" => {
            server.open_pairing();
            "Pairing is open for three minutes".to_owned()
        }
        "pairing.answer" => {
            tray::answer_pairing(body["accept"] == true)?;
            String::new()
        }
        "tablet.rename" => {
            server.rename(text("id")?, text("name")?)?;
            "Renamed".to_owned()
        }
        "tablet.access" => {
            let access = serde_json::from_value(body["access"].clone())
                .map_err(|_| "Choose what the tablet may do".to_owned())?;
            server.allow(text("id")?, access)?;
            "Saved".to_owned()
        }
        request if request.starts_with("usb.") => usb::window(&server.config, body)?,
        "update.check" => updates::check()?,
        "update.install" => updates::install()?,
        "tablet.forget" => {
            server.forget(text("id")?)?;
            "The tablet is forgotten".to_owned()
        }
        "strata.connect" => {
            if !calendar::connect(text("token")?)? {
                return Err(
                    "That is not a Strata access token. It starts with strata_pat_".to_owned(),
                );
            }
            server.hub.poke("calendar");
            "Strata is connected".to_owned()
        }
        "strata.disconnect" => {
            credentials::delete(credentials::STRATA).map_err(|error| error.message())?;
            server.hub.poke("calendar");
            "Strata is disconnected".to_owned()
        }
        "strata.page" => apps::open_link(&calendar::token_page())?,
        "discord.connect" => {
            let source = if discord::set_up().is_some() {
                discord::Source::Saved
            } else {
                discord::from_text(text("token")?)
                    .ok_or("Paste the client ID, a space, then the client secret")?
            };
            server.actions.discord.connect(source)?
        }
        "discord.disconnect" => server.actions.discord.disconnect()?,
        "discord.page" => apps::open_link("https://discord.com/developers/applications")?,
        "sensors.switch" => helper::switch(body["on"] == true)?,
        "sensors.driver" => apps::open_link(helper::DRIVER_PAGE)?,
        "notify" => {
            let quiet = body["on"] != true;
            save(&|settings| settings.quiet = quiet)?;
            String::new()
        }
        "feature" => {
            server
                .actions
                .features
                .turn(text("id")?, body["on"] == true)?;
            routines::wake();
            server.window.change(|state| state.desk += 1);
            String::new()
        }
        "startup" => {
            tray::set_startup(body["on"] == true)
                .map_err(|error| format!("Windows did not change it: {}", error.message()))?;
            String::new()
        }
        request if request.starts_with("approvals.") => {
            let answer = approvals::window(server.config.folder(), body)?;
            if request == "approvals.list" {
                return Ok(answer);
            }
            server.hub.poke("approvals");
            answer.as_str().unwrap_or_default().to_owned()
        }
        request if request.starts_with("service.") => {
            let done = server.actions.services.act(&server.config, body);
            for topic in server
                .actions
                .services
                .topics(body["service"].as_str().unwrap_or_default())
            {
                server.hub.poke(topic);
            }
            server.window.change(|state| state.pc += 1);
            done?
        }
        "command.save" => {
            let name = text("name")?.to_owned();
            let old = body["old"].as_str();
            text("path")?;
            let command = serde_json::from_value::<Command>(body.clone())
                .map_err(|_| "The arguments must be a list of text".to_owned())
                .and_then(routines::clean)?;
            if old != Some(name.as_str())
                && server
                    .config
                    .read(|settings| settings.commands.contains_key(&name))
            {
                return Err(format!("There is already a command called {name}"));
            }
            save(&|settings| {
                if let Some(old) = old {
                    settings.commands.remove(old);
                }
                settings.commands.insert(name.clone(), command.clone());
            })?;
            format!("{name} is saved")
        }
        "command.remove" => {
            let name = text("name")?;
            save(&|settings| {
                settings.commands.remove(name);
            })?;
            format!("{name} is removed")
        }
        "command.test" => {
            let done = actions::command(&server.config, text("name")?).map(Value::from);
            server.window.record("command", &done);
            return done;
        }
        "routine" => {
            let message = &body["message"];
            let done = server.actions.run(message, &mut Default::default());
            server
                .window
                .record(message["act"].as_str().unwrap_or_default(), &done);
            server.window.change(|state| state.pc += 1);
            return done;
        }
        "log" => {
            tray::open(server.config.folder().join("slate.log").as_os_str());
            String::new()
        }
        "folder" => {
            tray::open(server.config.folder().as_os_str());
            String::new()
        }
        other => return Err(format!("unknown request {other}")),
    };
    server.window.change(|state| state.pc += 1);
    Ok(said.into())
}

fn connections(server: &Server) -> Value {
    let one = |id: &str, name: &str, about: &str, done: Result<(), String>| json!({"id": id, "name": name, "about": about, "ok": done.is_ok(), "why": done.err()});
    let running = |found: bool, why: &str| found.then_some(()).ok_or_else(|| why.to_owned());
    let strata = if !calendar::connected() {
        Err("No access token yet".to_owned())
    } else if server
        .hub
        .last("calendar")
        .is_some_and(|calendar| calendar["strata"] == "refused")
    {
        Err("Strata refused the token. Connect again with a new one".to_owned())
    } else {
        Ok(())
    };
    let signed_in = discord::set_up();
    let mut voice = one(
        "discord",
        "Discord",
        "Calls, people and voice settings",
        match signed_in {
            Some(true) => server.actions.discord.check(),
            Some(false) => Err("Sign in again, then press Authorize in Discord".to_owned()),
            None => Err("Not set up yet".to_owned()),
        },
    );
    voice["saved"] = signed_in.is_some().into();
    let github = std::process::Command::new("gh")
        .args(["auth", "status", "--active"])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|_| "The GitHub command line tool is not installed".to_owned())
        .and_then(|done| {
            running(
                done.status.success(),
                "Not signed in. Run gh auth login in a terminal",
            )
        });
    json!([
        one("strata", "Strata", "Calendar events and tasks", strata),
        voice,
        one(
            "github",
            "GitHub",
            "Through the GitHub command line tool",
            github
        ),
        one(
            "docker",
            "Docker",
            "Containers on this PC",
            running(
                Path::new(r"\\.\pipe\docker_engine").exists(),
                "Docker Desktop is not running",
            ),
        ),
        one(
            "lattice",
            "Lattice",
            "Agent sessions",
            running(LATTICE.running(), "Lattice is not running"),
        ),
        one(
            "beacon",
            "Beacon",
            "Agent approvals",
            running(BEACON.running(), "Beacon is not running"),
        ),
        if shadowplay::installed() {
            one(
                "nvidia",
                "NVIDIA app",
                "Recording, clips and screenshots",
                server
                    .actions
                    .shadowplay
                    .status(Duration::from_secs(1))
                    .map(|_| ()),
            )
        } else {
            one(
                "gamebar",
                "Xbox Game Bar",
                "Recording, clips and screenshots",
                Ok(()),
            )
        },
        one(
            "sonar",
            "SteelSeries Sonar",
            "Mixer and routing",
            server.actions.sonar.address().map(|_| ()),
        ),
    ])
}
