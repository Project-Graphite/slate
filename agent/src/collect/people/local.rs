use crate::collect::games::{STEAM, registry_text};
use crate::collect::startup;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

const FIRST_ID: u64 = 76_561_197_960_265_728;

pub struct Kept {
    pub me: String,
    pub friends: Vec<String>,
}

pub fn read() -> Result<Kept, String> {
    let steam = registry_text(HKEY_CURRENT_USER, STEAM, "SteamPath")
        .ok_or("Steam is not installed on this PC")?;
    let signed_in = startup::registry(
        HKEY_CURRENT_USER,
        &format!(r"{STEAM}\ActiveProcess"),
        "ActiveUser",
        RRF_RT_REG_DWORD,
    )
    .map_or(0, |bytes| startup::number(&bytes));
    let (me, file) = account(&Path::new(&steam).join("userdata"), signed_in)
        .ok_or("Sign in to Steam on this PC to see your friends")?;
    let text = fs::read_to_string(file)
        .map_err(|error| format!("Slate could not read Steam's list of friends: {error}"))?;
    Ok(Kept {
        me: long(me),
        friends: friends(&text, me),
    })
}

fn long(account: u32) -> String {
    (FIRST_ID + u64::from(account)).to_string()
}

pub fn short(id: &str) -> Option<u64> {
    id.parse::<u64>().ok()?.checked_sub(FIRST_ID)
}

fn account(folder: &Path, signed_in: u32) -> Option<(u32, PathBuf)> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|user| {
            let account = user.file_name().to_str()?.parse::<u32>().ok()?;
            let file = user.path().join(r"config\localconfig.vdf");
            let changed = file.metadata().ok()?.modified().ok()?;
            Some((account == signed_in, changed, account, file))
        })
        .filter(|(_, _, account, _)| *account != 0)
        .max()
        .map(|(_, _, account, file)| (account, file))
}

fn friends(config: &str, me: u32) -> Vec<String> {
    let mut path = Vec::new();
    let mut found = BTreeSet::new();
    let mut block = "";
    for line in config.lines().map(str::trim) {
        match line.split('"').collect::<Vec<_>>()[..] {
            ["{"] => path.push(block),
            ["}"] => {
                path.pop();
            }
            [_, name, _] => block = name,
            [_, "name", ..] => {
                if let [_, "friends", account] = path[..] {
                    found.extend(account.parse::<u32>().ok().filter(|friend| *friend != me));
                }
            }
            _ => {}
        }
    }
    found.into_iter().map(long).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#""UserLocalConfigStore"
{
	"friends"
	{
		"PersonaName"		"Me"
		"22202"
		{
			"NameHistory"
			{
				"0"		"Old name"
			}
			"name"		"Ann \"the ant\" {"
		}
		"103582791429521412"
		{
			"name"		"A group"
		}
		"7"
		{
			"name"		"Me"
		}
		"9"
		{
			"nickname"		"Without a name"
		}
	}
	"Software"
	{
		"5"
		{
			"name"		"Not a friend"
		}
	}
}
"#;

    #[test]
    fn friends_are_read_from_steams_own_settings_without_groups_and_oneself() {
        assert_eq!(friends(CONFIG, 7), ["76561197960287930"]);
        assert_eq!(short("76561197960287930"), Some(22_202));
        assert_eq!(short("12"), None);
    }

    #[test]
    fn the_signed_in_account_is_used_and_else_the_one_used_last() {
        let folder = std::env::temp_dir().join(format!("slate-steam-{}", std::process::id()));
        for account in ["0", "11", "12", "anonymous"] {
            let config = folder.join(account).join("config");
            fs::create_dir_all(&config).unwrap();
            fs::write(config.join("localconfig.vdf"), "").unwrap();
        }
        let older = fs::File::options()
            .write(true)
            .open(folder.join(r"11\config\localconfig.vdf"))
            .unwrap();
        older.set_modified(std::time::UNIX_EPOCH).unwrap();
        drop(older);
        assert_eq!(account(&folder, 11).unwrap().0, 11);
        assert_eq!(account(&folder, 0).unwrap().0, 12);
        assert_eq!(account(&folder, 99).unwrap().0, 12);
        fs::remove_dir_all(folder).unwrap();
    }
}
