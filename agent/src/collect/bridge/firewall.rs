use crate::collect::sensors::helper;
use crate::collect::startup::{registry, text, values};
use std::os::windows::process::CommandExt;
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, NET_FW_PROFILE_TYPE2, NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE,
    NET_FW_PROFILE2_PUBLIC, NetFwPolicy2,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

const RULES: &str =
    r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
const NEARBY: &str = "LocalSubnet,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10";
const PROFILES: [(NET_FW_PROFILE_TYPE2, &str); 3] = [
    (NET_FW_PROFILE2_DOMAIN, "Domain"),
    (NET_FW_PROFILE2_PRIVATE, "Private"),
    (NET_FW_PROFILE2_PUBLIC, "Public"),
];

fn admits(rules: &[String], program: &str, profile: &str) -> bool {
    let mut admitted = false;
    for rule in rules {
        let parts = rule
            .split('|')
            .filter_map(|part| part.split_once('='))
            .collect::<Vec<_>>();
        let says = |key: &str, wanted: &str| {
            parts
                .iter()
                .any(|(name, value)| *name == key && value.eq_ignore_ascii_case(wanted))
        };
        let any = |key: &str| !parts.iter().any(|(name, _)| *name == key);
        if !says("Active", "TRUE")
            || !says("Dir", "In")
            || !says("App", program)
            || !(any("Profile") || says("Profile", profile))
            || !(any("Protocol") || says("Protocol", "6"))
        {
            continue;
        }
        if says("Action", "Block") {
            return false;
        }
        admitted = true;
    }
    admitted
}

fn networks(policy: &INetFwPolicy2) -> Result<i32, String> {
    unsafe { policy.CurrentProfileTypes() }.map_err(|error| error.message())
}

pub fn keeps_devices_out() -> Result<bool, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let program = program.to_str().ok_or("Slate's folder cannot be read")?;
    let rules = values(HKEY_LOCAL_MACHINE, RULES)
        .iter()
        .filter_map(|name| registry(HKEY_LOCAL_MACHINE, RULES, name, RRF_RT_REG_SZ))
        .map(|bytes| text(&bytes))
        .collect::<Vec<_>>();
    unsafe {
        let policy = CoCreateInstance::<_, INetFwPolicy2>(&NetFwPolicy2, None, CLSCTX_ALL)
            .map_err(|error| error.message())?;
        let current = networks(&policy)?;
        for (kind, name) in PROFILES {
            if current & kind.0 != 0
                && policy
                    .get_FirewallEnabled(kind)
                    .map_err(|error| error.message())?
                    .as_bool()
                && !admits(&rules, program, name)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub fn let_devices_in() -> Result<String, String> {
    match helper::elevate("--let-devices-in")? {
        0 => Ok("Your devices can reach this PC now".to_owned()),
        _ => Err("Windows could not update the firewall settings".to_owned()),
    }
}

pub fn let_in_as_admin() -> Result<i32, String> {
    crate::collect::audio::prepare();
    let policy: INetFwPolicy2 = unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_ALL) }
        .map_err(|error| error.message())?;
    let public = networks(&policy)? & NET_FW_PROFILE2_PUBLIC.0 != 0;
    forget()?;
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let done = helper::system("netsh.exe")
        .args([
            "advfirewall",
            "firewall",
            "add",
            "rule",
            "name=Slate",
            "dir=in",
            "action=allow",
            if public {
                "profile=any"
            } else {
                "profile=private,domain"
            },
        ])
        .raw_arg(format!("program=\"{}\"", program.display()))
        .arg(format!("remoteip={NEARBY}"))
        .status()
        .map_err(|error| error.to_string())?;
    Ok(i32::from(!done.success()))
}

pub fn forget() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    helper::system("netsh.exe")
        .args(["advfirewall", "firewall", "delete", "rule", "name=all"])
        .raw_arg(format!("program=\"{}\"", program.display()))
        .status()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLATE: &str = r"C:\Slate\Slate.exe";

    fn rule(action: &str, more: &str) -> String {
        format!(
            r"v2.10|Action={action}|Active=TRUE|Dir=In|{more}App=c:\slate\slate.exe|Name=slate.exe|"
        )
    }

    #[test]
    fn devices_get_in_only_when_a_rule_for_this_network_lets_them() {
        let home = rule("Allow", "Protocol=6|Profile=Private|");
        assert!(admits(std::slice::from_ref(&home), SLATE, "Private"));
        assert!(!admits(std::slice::from_ref(&home), SLATE, "Public"));
        assert!(!admits(
            std::slice::from_ref(&home),
            r"C:\Other\Slate.exe",
            "Private"
        ));
        assert!(!admits(&[], SLATE, "Private"));
        assert!(!admits(&[rule("Allow", "Protocol=17|")], SLATE, "Private"));
        assert!(admits(&[rule("Allow", "")], SLATE, "Public"));
        assert!(!admits(
            &[home.clone(), rule("Block", "Protocol=6|Profile=Private|")],
            SLATE,
            "Private"
        ));
        let resting = home.replace("Active=TRUE", "Active=FALSE");
        assert!(!admits(&[resting], SLATE, "Private"));
    }

    #[test]
    #[ignore = "reads the firewall of this PC"]
    fn show_whether_windows_keeps_devices_out() {
        println!("{:?}", keeps_devices_out());
    }
}
