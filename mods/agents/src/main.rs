mod approvals;
mod beacon;
mod coding;
mod common;
mod lattice;
mod limits;
mod local;
mod quotas;
mod requests;
mod sessions;
mod transcript;

use std::path::Path;

fn main() {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let arguments = arguments.iter().map(String::as_str).collect::<Vec<_>>();
    match arguments[..] {
        ["agents"] => slate_mod::run(coding::start),
        ["beacon"] => slate_mod::run(beacon::start),
        ["lattice"] => slate_mod::run(lattice::start),
        ["hook", agent, folder] => approvals::hook(agent, Path::new(folder)),
        ["hook", ..] => {}
        _ => eprintln!("This program is three mods for Slate. Slate starts it"),
    }
}
