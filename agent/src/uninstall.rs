use crate::collect::bridge::shelf;
use crate::collect::extrascreen::driver;
use crate::collect::sensors::helper;
use crate::collect::startup;
use crate::collect::voice::model;
use crate::{config, credentials};
use std::path::Path;
use std::sync::Arc;
use std::{env, fs, io};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

const RULES: &str =
    r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";

fn names(rule: &str, program: &Path) -> bool {
    let program = program.to_string_lossy().to_lowercase();
    rule.split('|').any(|part| {
        part.strip_prefix("App=")
            .is_some_and(|app| app.to_lowercase() == program)
    })
}

fn allowed_through_the_firewall(program: &Path) -> bool {
    startup::values(HKEY_LOCAL_MACHINE, RULES)
        .iter()
        .any(|name| {
            startup::registry(HKEY_LOCAL_MACHINE, RULES, name, RRF_RT_REG_SZ)
                .is_some_and(|rule| names(&startup::text(&rule), program))
        })
}

fn remove_what_needs_an_administrator(program: &Path) -> Vec<String> {
    if !helper::installed() && !driver::ours() && !allowed_through_the_firewall(program) {
        return Vec::new();
    }
    helper::uninstall();
    let mut left = Vec::new();
    if helper::installed() {
        left.push("The CPU temperature helper stays, because removing it needs administrator permission. In a terminal opened as administrator, delete the scheduled task whose name starts with \"Slate sensors\" and the folder Slate in Program Files.".to_owned());
    }
    if driver::ours() {
        left.push("The screen driver stays, because removing it needs administrator permission. In Device Manager, under Display adapters, uninstall Virtual Display Driver, then delete the folder Slate in Program Files.".to_owned());
    }
    if allowed_through_the_firewall(program) {
        left.push(format!(
            "The firewall rules for Slate stay, because removing them needs administrator permission. In a terminal opened as administrator, run: netsh advfirewall firewall delete rule name=all program=\"{}\"",
            program.display()
        ));
    }
    left
}

pub fn run(report: &Path, forget: bool) -> io::Result<()> {
    let folder = config::folder()?;
    let mut left = remove_what_needs_an_administrator(&env::current_exe()?);
    let speech = model::folder(&folder);
    if let Err(error) = fs::remove_dir_all(&speech)
        && error.kind() != io::ErrorKind::NotFound
    {
        left.push(format!(
            "The speech model stays in {}: {error}",
            speech.display()
        ));
    }
    let mods = folder.join("mods");
    match config::Config::load().and_then(|config| shelf::leave(&Arc::new(config))) {
        Ok(stays) => {
            if forget && stays.is_empty() {
                let _ = fs::remove_dir_all(&mods);
            }
            left.extend(stays);
        }
        Err(error) => left.push(format!("Some mods stay in {}: {error}", mods.display())),
    }
    if forget && let Err(error) = credentials::forget("Slate/") {
        left.push(format!(
            "Some saved sign-ins stay in Windows Credential Manager: {error}"
        ));
    }
    let said = if left.is_empty() {
        String::new()
    } else {
        format!("\u{feff}{}", left.join("\n\n"))
    };
    fs::write(report, said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_firewall_rule_is_slates_only_when_it_names_this_program() {
        let rule = r"v2.10|Action=Allow|Dir=In|App=C:\users\a\appdata\local\programs\slate\slate.exe|Name=slate.exe|";
        assert!(names(
            rule,
            Path::new(r"C:\Users\A\AppData\Local\Programs\Slate\Slate.exe")
        ));
        assert!(!names(rule, Path::new(r"C:\dev\slate\Slate.exe")));
    }
}
