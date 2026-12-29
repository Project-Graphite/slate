use super::{SHARE, UNSHARE};
use crate::collect::bridge::{firewall, shelf, updates, usb};
use crate::collect::sensors::helper;
use crate::collect::{
    discord, extrascreen, looks, monitors, network, offers, pad, program, routines, weather,
};
use crate::config::{Command, Settings};
use crate::server::{Server, computer_name};
use crate::{actions, apps, clipboard, tray};
use graphite_notifications as notifications;
use serde_json::{Value, json};
use std::sync::Arc;

pub fn state(server: &Server) -> Value {
    let routes = server.hub.routes();
    let settings = server.config.read(Settings::clone);
    let (asking, wanted) = {
        let state = server.window.state.lock().unwrap();
        (state.pairing.clone(), state.wanted.clone())
    };
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "computer": computer_name(),
        "startup": tray::starts_with_windows(),
        "notify": !settings.quiet,
        "overlay": notifications::Settings::load(),
        "screens": monitors::choices(),
        "weather": settings.weather,
        "commands": settings.commands,
        "snippets": settings.snippets,
        "targets": network::watched(&settings),
        "wake": settings.wake,
        "services": server.actions.services.state(&server.config),
        "discord": server.actions.discord.told(),
        "mods": server.actions.mods.state(&server.actions.services),
        "tablets": settings
            .devices
            .iter()
            .map(|device| {
                let (by, app) = routes.get(&device.id).copied().unzip();
                let app = app.flatten();
                json!({
                    "id": device.id,
                    "name": device.name,
                    "access": device.access,
                    "connected": by.is_some(),
                    "by": by,
                    "newer": by.and_then(|_| updates::newer_app(app.unwrap_or_default())),
                    "updates": app.is_some(),
                })
            })
            .collect::<Vec<_>>(),
        "pairing": {
            "seconds": server.pairing_left(),
            "name": asking.as_ref().map(|asking| &asking.0),
            "code": asking.as_ref().map(|asking| &asking.1),
        },
        "wanted": wanted.map(|(id, at)| json!({"id": id, "at": at})),
        "done": server.window.state.lock().unwrap().done.clone(),
        "usb": usb::state(&server.config),
        "update": updates::state(),
        "shelf": shelf::state(&server.config),
        "rules": server.hub.last("rules"),
        "sensors": {"on": helper::installed(), "driver": helper::driver()},
        "extrascreen": extrascreen::state(&server.config),
    })
}

pub fn act(server: &Arc<Server>, body: &Value) -> Result<Value, String> {
    let text = |key: &str| {
        body[key]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| format!("Fill in the {key}"))
    };
    let save = |change: &dyn Fn(&mut Settings)| {
        server
            .config
            .update(change)
            .map_err(|error| format!("Settings not saved: {error}"))
    };
    let said = match body["do"].as_str().unwrap_or_default() {
        "mods.check" => {
            server
                .actions
                .mods
                .check(&server.actions, body["id"].as_str())?;
            String::new()
        }
        "screen.watch" => {
            let on = body["on"] == true;
            if server.window.watching(on) {
                server
                    .hub
                    .broadcast(if on { SHARE } else { UNSHARE }.into());
            }
            return Ok(Value::Null);
        }
        "mods.later" => {
            server.actions.mods.answered(&[text("id")?])?;
            offers::publish(&server.actions);
            String::new()
        }
        "shelf.look" => {
            shelf::look();
            String::new()
        }
        "shelf.get" => {
            let telling = server.clone();
            shelf::get(&server.actions, text("id")?, move || {
                telling.window.tablets_changed();
            })?;
            String::new()
        }
        "shelf.remove" => {
            shelf::remove(&server.actions, text("id")?)?;
            "Removed".to_owned()
        }
        "mods.get" => apps::open_link(server.actions.mods.link(text("id")?)?)?,
        "apps" => return apps::list().map_err(|error| error.message()),
        "calendar" => {
            return server
                .actions
                .run(&body["message"], &mut Default::default());
        }
        "places" => return weather::search(text("query")?),
        "pad" | "sound" => {
            return server
                .actions
                .run(&body["message"], &mut Default::default());
        }
        request if request.starts_with("look.") => {
            let mut wanted = body.clone();
            wanted["act"] = request.into();
            return looks::act(&wanted);
        }
        "place" => {
            let said = weather::choose(&server.config, body)?;
            server.hub.poke("weather");
            pad::refresh();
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
        "devices.rest" => server.rest_devices()?,
        "devices.reach" => {
            return Ok(json!({
                "addresses": network::addresses(),
                "blocked": firewall::keeps_devices_out()?,
            }));
        }
        "devices.admit" => firewall::let_devices_in()?,
        "tablet.update" => {
            if !server.hub.send(text("id")?, "{\"t\":\"update\"}\n".into()) {
                return Err("Device not connected".to_owned());
            }
            "Check the device. Android may ask for permission to install the update".to_owned()
        }
        "tablet.rename" => {
            server.rename(text("id")?, text("name")?)?;
            "Renamed".to_owned()
        }
        "tablet.access" => {
            let access = serde_json::from_value(body["access"].clone())
                .map_err(|_| "Choose what the device may do".to_owned())?;
            server.allow(text("id")?, access)?;
            "Saved".to_owned()
        }
        request if request.starts_with("usb.") => usb::window(&server.config, body)?,
        "update.check" => updates::check()?,
        "update.install" => updates::install()?,
        "tablet.forget" => {
            server.forget(text("id")?)?;
            "Device unpaired".to_owned()
        }
        "discord.connect" => {
            if let Some(why) = server.actions.mods.refuses("discord") {
                return Err(why);
            }
            server.actions.discord.connect(discord::Source::Saved)?
        }
        "discord.paste" => {
            if let Some(why) = server.actions.mods.refuses("discord") {
                return Err(why);
            }
            server
                .actions
                .discord
                .take(&clipboard::text().unwrap_or_default())?
        }
        "discord.disconnect" => server.actions.discord.disconnect()?,
        "discord.page" => discord::Discord::page()?,
        "sensors.switch" => helper::switch(body["on"] == true)?,
        "sensors.driver" => apps::open_link(helper::DRIVER_PAGE)?,
        "extrascreen.driver" => extrascreen::switch(body["on"] == true)?,
        "extrascreen.keys" => {
            extrascreen::choose(
                &server.config,
                body["keys"].as_str().unwrap_or_default().trim(),
            )?;
            String::new()
        }
        "extrascreen.mouse" => {
            let roams = body["roams"] == true;
            save(&|settings| settings.mouse_roams = roams)?;
            String::new()
        }
        "notify" => {
            let quiet = body["on"] != true;
            save(&|settings| settings.quiet = quiet)?;
            String::new()
        }
        "overlay" => {
            serde_json::from_value::<notifications::Settings>(body["overlay"].clone())
                .map_err(|_| "Choose how messages look".to_owned())?
                .save()
                .map_err(|error| format!("Place not saved: {error}"))?;
            notifications::example();
            String::new()
        }
        "mod" => {
            server.actions.turn(text("id")?, body["on"] == true)?;
            server.window.boards_changed();
            String::new()
        }
        "startup" => {
            tray::set_startup(body["on"] == true)
                .map_err(|error| format!("Windows did not change it: {}", error.message()))?;
            String::new()
        }
        request if request.starts_with("service.") => {
            let done = server.actions.services.act(&server.config, body);
            program::settings_changed(&server.config, body["service"].as_str().unwrap_or_default());
            server
                .actions
                .mods
                .forget(body["service"].as_str().unwrap_or_default());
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
                .map_err(|_| "Arguments must be a list of text".to_owned())
                .and_then(routines::clean)?;
            if old != Some(name.as_str())
                && server
                    .config
                    .read(|settings| settings.commands.contains_key(&name))
            {
                return Err(format!("Command {name} already exists"));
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
        "command.output" => return Ok(routines::output(text("name")?)),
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
