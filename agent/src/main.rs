#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod apps;
mod board;
mod clipboard;
mod collect;
mod config;
mod credentials;
mod discovery;
mod download;
mod hotkeys;
mod hub;
mod icons;
mod identity;
mod input;
mod keys;
mod log;
mod mods;
mod overlay;
mod registry;
mod removed;
mod server;
mod services;
mod socket;
mod tray;
mod uninstall;
mod wait;
mod window;

use collect::bridge::{shelf, updates, usb};
use collect::program;
use std::error::Error;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::thread;

fn main() {
    if let Err(error) = run() {
        log::write(&format!("stopped: {error}"));
        tray::alert(&format!("Couldn't start Slate.\n\n{error}"));
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let given = std::env::args().skip(1).collect::<Vec<_>>();
    if let Some(code) = collect::sensors::helper::run(&given) {
        std::process::exit(code);
    }
    let mut address = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "hook" => return Ok(()),
            "--uninstall" => {
                let report = args.next().ok_or("--uninstall needs a file")?;
                uninstall::run(report.as_ref(), args.next().as_deref() == Some("--forget"))?;
                return Ok(());
            }
            "--bind" => address = args.next().ok_or("--bind needs an address")?.parse()?,
            "--after" => updates::wait_for(args.next().ok_or("--after needs a process")?.parse()?),
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let Some(_only) = tray::claim_single_instance()? else {
        return Ok(());
    };
    let config = Arc::new(config::Config::load()?);
    log::open(config.folder());
    config.forget_removed();
    config.bring_strata();
    let identity = identity::Identity::load(config.folder())?;
    let hub = Arc::new(hub::Hub::default());
    shelf::settle(&config);
    let mut registry = registry::Registry::new(hub.clone(), config.clone());
    collect::register(&mut registry);
    let watched = std::mem::take(&mut registry.watched);
    let always = std::mem::take(&mut registry.always);
    let actions = Arc::new(actions::Actions::new(registry));
    collect::start(&hub, &config, &actions, watched, always);
    let server = Arc::new(server::Server::new(
        hub.clone(),
        config.clone(),
        actions,
        identity,
    )?);
    let (telling, changing, hiding) = (server.clone(), server.clone(), server.clone());
    program::open(program::Door {
        told: Box::new(move |device| telling.boards.told(device)),
        change: Box::new(move |device, op| changing.boards.window(&changing, device, op)),
        hides: Box::new(move |topic| hiding.actions.mods.hides(topic)),
    });
    let (showing, telling) = (server.clone(), server.clone());
    let _ = server.actions.window.set(actions::Window {
        show: Box::new(move |id| window::show(&showing, id)),
        news: Box::new(move || telling.window.tablets_changed()),
    });
    let moving = server.clone();
    overlay::start(&config, move || moving.window.tablets_changed());
    let plugging = server.clone();
    usb::start(config, move || plugging.window.tablets_changed());
    let listener = server::bind(address)?;
    let accepting = server.clone();
    thread::spawn(move || accepting.listen(listener));
    let answering = server.clone();
    thread::spawn(move || {
        if let Err(error) = discovery::answer(address, answering) {
            log::write(&format!("discovery is off: {error}"));
        }
    });
    tray::run(server)?;
    Ok(())
}
