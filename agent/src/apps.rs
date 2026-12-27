use crate::wait::until;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::{PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::{DeleteObject, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, IWICImagingFactory, WICBitmapEncoderNoCache,
    WICBitmapUseAlpha,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2,
    IShellItemImageFactory, KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHCreateMemStream,
    SHGetKnownFolderItem, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, SIIGBF_BIGGERSIZEOK,
    SIIGBF_ICONONLY, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SW_SHOWNORMAL};
use windows::core::{GUID, HSTRING, Interface, PWSTR, Result, w};

const ICON: i32 = 144;
const PLAIN: &str = r"\System32\whoami.exe";
const LINK_TARGET: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25),
    pid: 2,
};
const FILE_DESCRIPTION: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x0cef7d53_fa64_11d1_a203_0000f81fedee),
    pid: 3,
};
const PACKAGE_FOLDER: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 15,
};

static WINDOWS: LazyLock<String> =
    LazyLock::new(|| std::env::var("SystemRoot").expect("Windows says where it is"));

fn programs() -> &'static Mutex<HashMap<String, String>> {
    static PROGRAMS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    PROGRAMS.get_or_init(Mutex::default)
}

pub fn remember_program(name: &str, path: &str) {
    if !path.is_empty() {
        programs()
            .lock()
            .unwrap()
            .insert(name.to_owned(), path.to_owned());
    }
}

pub fn title(path: &str) -> String {
    static TITLES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    TITLES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap()
        .entry(path.to_owned())
        .or_insert_with(|| description(path).unwrap_or_else(|| program_name(path)))
        .clone()
}

fn description(path: &str) -> Option<String> {
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        Some(take(item.GetString(&FILE_DESCRIPTION).ok()?)).filter(|text| !text.trim().is_empty())
    }
}

fn program_name(path: &str) -> String {
    let file = path.rsplit('\\').next().unwrap_or(path);
    let name = file.strip_suffix(".exe").unwrap_or(file);
    let mut letters = name.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn take(text: PWSTR) -> String {
    unsafe {
        let result = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        result
    }
}

#[derive(Default)]
struct Known {
    apps: Vec<App>,
    entries: HashMap<(String, String), Option<String>>,
}

static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);

#[derive(Clone, Default)]
pub struct App {
    pub name: String,
    pub id: String,
    pub target: String,
    package: String,
}

impl App {
    fn group(&self, windows: &str) -> &'static str {
        let target = self.target.to_lowercase();
        let file = target.rsplit(['\\', '/']).next().unwrap_or_default();
        let link = ["http:", "https:", "file:"]
            .iter()
            .any(|start| target.starts_with(start));
        let page = target.get(1..3) == Some(r":\")
            && match file.rsplit_once('.') {
                Some((_, kind)) => matches!(
                    kind,
                    "chm" | "htm" | "html" | "md" | "pdf" | "rtf" | "txt" | "url"
                ),
                None => true,
            };
        if link || page || file == "msiexec.exe" || self.name.starts_with("Uninstall ") {
            "extra"
        } else if self.id.contains("_cw5n1h2txyewy!")
            || target.starts_with(&format!(r"{}\", windows.to_lowercase()))
        {
            "system"
        } else {
            "app"
        }
    }
}

fn within(path: &str, folder: &str) -> bool {
    !folder.is_empty()
        && path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('\\'))
}

fn belonging<'a>(apps: &'a [App], path: &str, name: &str) -> Option<&'a App> {
    let path = path.to_lowercase();
    let of = |app: &App| {
        let target = app.target.to_lowercase();
        let folder = target
            .strip_suffix(".exe")
            .and_then(|program| program.rsplit_once('\\'))
            .map_or("", |(folder, _)| folder);
        let named = app.name.eq_ignore_ascii_case(name);
        if within(&path, &app.package.to_lowercase()) {
            Some((3, usize::from(named)))
        } else if !path.is_empty() && target == path {
            Some((2, usize::from(named)))
        } else if named {
            Some((1, 0))
        } else {
            (folder.matches('\\').count() >= 2
                && within(&path, folder)
                && app.group(WINDOWS.as_str()) == "app")
                .then_some((0, folder.len()))
        }
    };
    apps.iter()
        .rev()
        .filter_map(|app| Some((of(app)?, app)))
        .max_by_key(|(fits, _)| *fits)
        .map(|(_, app)| app)
}

pub fn entry(path: &str, name: &str) -> Option<String> {
    if KNOWN.lock().unwrap().apps.is_empty() {
        found().ok()?;
    }
    let Known { apps, entries } = &mut *KNOWN.lock().unwrap();
    entries
        .entry((path.to_owned(), name.to_owned()))
        .or_insert_with(|| belonging(apps, path, name).map(|app| app.id.clone()))
        .clone()
}

fn listed(apps: &[App]) -> Value {
    apps.iter()
        .map(|app| json!({"name": app.name, "id": app.id}))
        .collect()
}

pub fn list() -> Result<Value> {
    found().map(|apps| listed(&apps))
}

pub fn grouped(is_game: impl Fn(&App) -> bool) -> std::result::Result<Value, String> {
    Ok(found()
        .map_err(|error| error.message())?
        .iter()
        .map(|app| {
            let group = if is_game(app) {
                "game"
            } else {
                app.group(&WINDOWS)
            };
            json!({"name": app.name, "id": app.id, "group": group})
        })
        .collect())
}

fn found() -> Result<Vec<App>> {
    crate::collect::audio::prepare();
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut found = Vec::new();
        loop {
            let mut item = [None];
            let mut count = 0;
            if items.Next(&mut item, Some(&mut count)).is_err() || count == 0 {
                break;
            }
            let Some(item) = item[0].take() else { break };
            let about: IShellItem2 = item.cast()?;
            let text = |key: &PROPERTYKEY| about.GetString(key).map(take).unwrap_or_default();
            found.push(App {
                name: take(item.GetDisplayName(SIGDN_NORMALDISPLAY)?),
                id: take(item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)?),
                target: text(&LINK_TARGET),
                package: text(&PACKAGE_FOLDER),
            });
        }
        found.sort_by_key(|app| app.name.to_lowercase());
        *KNOWN.lock().unwrap() = Known {
            apps: found.clone(),
            entries: HashMap::new(),
        };
        Ok(found)
    }
}

pub fn known() -> std::result::Result<Value, String> {
    let apps = listed(&KNOWN.lock().unwrap().apps);
    if apps == json!([]) {
        list().map_err(|error| error.message())
    } else {
        Ok(apps)
    }
}

fn installed(wanted: &str) -> std::result::Result<App, String> {
    if let Some(app) = find(&KNOWN.lock().unwrap().apps, wanted) {
        return Ok(app);
    }
    find(&found().map_err(|error| error.message())?, wanted)
        .ok_or_else(|| format!("{wanted} is not installed on this PC"))
}

fn find(apps: &[App], wanted: &str) -> Option<App> {
    apps.iter()
        .find(|app| app.id == wanted)
        .or_else(|| apps.iter().find(|app| app.name == wanted))
        .cloned()
}

pub fn open(app: &str) -> std::result::Result<String, String> {
    let App { id, name, .. } = installed(app)?;
    let front = || unsafe { GetForegroundWindow() };
    let before = front();
    execute(&format!(r"shell:AppsFolder\{id}"))?;
    Ok(
        if until(Duration::from_secs(4), || {
            !front().is_invalid() && front() != before
        }) {
            format!("{name} is open")
        } else {
            format!("Windows started {name}")
        },
    )
}

pub fn web_link(typed: &str) -> std::result::Result<String, String> {
    let typed = typed.trim();
    let bare = typed
        .split('/')
        .next()
        .is_some_and(|host| host.contains('.') && !host.contains([':', ' ']));
    let url = format!("{}{typed}", if bare { "https://" } else { "" });
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://"))
        || url.len() > 2_048
        || url.contains(|letter: char| letter.is_control() || letter == '"')
    {
        return Err("That is not a web link".to_owned());
    }
    Ok(url)
}

pub fn web_links(typed: &str) -> std::result::Result<Vec<String>, String> {
    let links = typed
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(web_link)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if links.is_empty() {
        return Err("Write the address of a web page".to_owned());
    }
    Ok(links)
}

pub fn open_link(typed: &str) -> std::result::Result<String, String> {
    let links = web_links(typed)?;
    links.iter().try_for_each(|link| execute(link))?;
    Ok(match links.as_slice() {
        [link] => format!(
            "Opened {}",
            link.split('/')
                .nth(2)
                .unwrap_or(link)
                .trim_start_matches("www.")
        ),
        links => format!("Opened {} web pages", links.len()),
    })
}

pub fn execute(target: &str) -> std::result::Result<(), String> {
    start(target, "", "")
}

pub fn start(target: &str, arguments: &str, folder: &str) -> std::result::Result<(), String> {
    crate::collect::audio::prepare();
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            &HSTRING::from(arguments),
            &HSTRING::from(folder),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err("Windows could not open it".to_owned())
    }
}

pub fn icon(message: &Value) -> std::result::Result<Value, String> {
    crate::collect::audio::prepare();
    let of = |id: &str| picture(&format!(r"shell:AppsFolder\{id}"));
    let found = match (message["app"].as_str(), message["program"].as_str()) {
        (Some(app), _) => of(&installed(app)?.id),
        (_, Some(program)) => {
            let path = programs().lock().unwrap().get(program).cloned();
            match path.as_deref().map(picture) {
                Some(Ok(Some(own))) => Ok(Some(own)),
                own => match entry(path.as_deref().unwrap_or_default(), program) {
                    Some(id) => of(&id),
                    None => own.ok_or("unknown program")?,
                },
            }
        }
        _ => return Err("an app is needed".to_owned()),
    };
    found
        .map(|picture| picture.map_or(Value::Null, |bytes| base64(&bytes).into()))
        .map_err(|error| error.message())
}

pub fn picture(target: &str) -> Result<Option<Vec<u8>>> {
    static NONE: OnceLock<Vec<u8>> = OnceLock::new();
    let found = png(target)?;
    let none = match NONE.get() {
        Some(none) => none,
        None => {
            let none = png(&format!("{}{PLAIN}", *WINDOWS))?;
            NONE.get_or_init(|| none)
        }
    };
    Ok(Some(found).filter(|found| found != none))
}

fn png(target: &str) -> Result<Vec<u8>> {
    unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(target), None)?;
        let bitmap = item.GetImage(
            SIZE { cx: ICON, cy: ICON },
            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
        )?;
        let encoded = encode(bitmap);
        let _ = DeleteObject(bitmap.into());
        encoded
    }
}

unsafe fn encode(bitmap: windows::Win32::Graphics::Gdi::HBITMAP) -> Result<Vec<u8>> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
        let source =
            factory.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapUseAlpha)?;
        let stream: IStream =
            SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::from_thread)?;
        frame.Initialize(None)?;
        frame.WriteSource(&source, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut about = STATSTG::default();
        stream.Stat(&mut about, STATFLAG_NONAME)?;
        let mut bytes = vec![0; about.cbSize as usize];
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut read = 0;
        stream
            .Read(
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                Some(&mut read),
            )
            .ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = u32::from(chunk[0]) << 16
            | u32::from(*chunk.get(1).unwrap_or(&0)) << 8
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for place in 0..4 {
            text.push(if place <= chunk.len() {
                char::from(LETTERS[(group >> (18 - 6 * place) & 63) as usize])
            } else {
                '='
            });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads_like_everyone_else() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
    }

    #[test]
    fn a_link_typed_without_its_start_is_a_web_link() {
        let link = |typed: &str| web_link(typed).unwrap();
        assert_eq!(link(" example.com/a b "), "https://example.com/a b");
        assert_eq!(link("http://nas:5000/"), "http://nas:5000/");
        for typed in ["", "not a link", "e.g. this", "javascript:alert(1)"] {
            assert!(web_link(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn every_line_is_a_web_page_of_its_own() {
        assert_eq!(
            web_links("a.com\r\n\n  b.com/c d \n").unwrap(),
            ["https://a.com", "https://b.com/c d"]
        );
        assert!(web_links("a.com\nnot a link").is_err());
        assert!(web_links(" \n ").is_err());
    }

    #[test]
    fn only_web_links_and_installed_apps_are_opened() {
        assert!(open_link("file:///C:/Windows/System32/calc.exe").is_err());
        assert!(open_link("ms-settings:display").is_err());
        assert!(open_link("https://a.b/\" & calc").is_err());
        assert!(open(r"..\..\evil").is_err());
        assert!(open("").is_err());
    }

    #[test]
    fn installed_apps_have_names_and_icons() {
        let apps = list().unwrap();
        let first = &apps.as_array().unwrap()[0];
        assert_eq!(
            installed(first["name"].as_str().unwrap()).unwrap().id,
            first["id"].as_str().unwrap()
        );
        assert!(!first["name"].as_str().unwrap().is_empty());
        assert!(
            icon(&json!({"app": first["id"]}))
                .unwrap()
                .as_str()
                .unwrap()
                .starts_with("iVBOR")
        );
    }

    #[test]
    fn help_and_windows_tools_are_kept_apart_from_apps() {
        let group = |name: &str, id: &str, target: &str| {
            App {
                name: name.to_owned(),
                id: id.to_owned(),
                target: target.to_owned(),
                ..App::default()
            }
            .group(r"C:\Windows")
        };
        for (name, target) in [
            ("7-Zip Help", r"C:\Program Files\7-Zip\7-zip.chm"),
            ("What is new", r"C:\Program Files\WinRAR\WhatsNew.txt"),
            ("Example Scripts", r"C:\Tools\Inno Setup 6\Examples"),
            ("Homepage", "https://nodejs.org/"),
            ("Release notes", "file://C:/PostgreSQL/release.html"),
            ("Uninstall Node.js", r"C:\Windows\SysWOW64\msiexec.exe"),
            ("Uninstall Tool X", r"C:\Tools\unins000.exe"),
        ] {
            assert_eq!(group(name, "x", target), "extra", "{name}");
        }
        for (name, id, target) in [
            ("Task Manager", "x", r"C:\WINDOWS\system32\taskmgr.exe"),
            ("Services", "x", r"C:\Windows\system32\services.msc"),
            (
                "Settings",
                "windows.immersivecontrolpanel_cw5n1h2txyewy!settings",
                "",
            ),
        ] {
            assert_eq!(group(name, id, target), "system", "{name}");
        }
        for (name, id, target) in [
            (
                "Notepad++",
                "x",
                r"C:\Program Files\Notepad++\notepad++.exe",
            ),
            (
                "Terminal",
                "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
                "",
            ),
            ("Terraria", "x", "steam://rungameid/105600"),
        ] {
            assert_eq!(group(name, id, target), "app", "{name}");
        }
    }

    #[test]
    fn a_running_program_is_matched_with_the_app_it_belongs_to() {
        let app = |name: &str, target: &str, package: &str| App {
            name: name.to_owned(),
            id: name.to_owned(),
            target: target.to_owned(),
            package: package.to_owned(),
        };
        let apps = [
            app(
                "Chat",
                "",
                r"C:\Program Files\WindowsApps\Chat_1.2_x64__abc",
            ),
            app("Racing", "", r"D:\XboxGames\Racing\Content"),
            app("Talk", r"C:\Users\me\AppData\Local\Talk\Update.exe", ""),
            app("Draw", r"C:\Program Files\Draw\draw.exe", ""),
            app("Write", r"C:\Program Files\Draw\write.exe", ""),
            app(
                "Uninstall Draw",
                r"C:\Program Files\Draw\more\unins000.exe",
                "",
            ),
            app("Loose", r"C:\Tools\loose.exe", ""),
            app("Command Prompt", r"C:\Windows\System32\cmd.exe", ""),
        ];
        for (path, name, expected) in [
            (
                r"C:\Program Files\WindowsApps\Chat_1.2_x64__abc\Root.exe",
                "Root",
                Some("Chat"),
            ),
            (
                r"d:\xboxgames\racing\content\bin\game.exe",
                "Shipping",
                Some("Racing"),
            ),
            (
                r"C:\Users\me\AppData\Local\Talk\app-1.0.9\Talk.exe",
                "Talk",
                Some("Talk"),
            ),
            (
                r"C:\Users\me\AppData\Local\Talk\app-1.0.9\voice.exe",
                "Voice",
                Some("Talk"),
            ),
            (r"C:\Program Files\Draw\WRITE.EXE", "Draw", Some("Write")),
            (
                r"C:\Program Files\Draw\more\helper.exe",
                "Helper",
                Some("Draw"),
            ),
            (r"C:\Tools\other\thing.exe", "Thing", None),
            (r"C:\Windows\System32\drivers\thing.exe", "Thing", None),
            ("", "Loose", Some("Loose")),
            ("", "Thing", None),
        ] {
            assert_eq!(
                belonging(&apps, path, name).map(|app| app.name.as_str()),
                expected,
                "{path}"
            );
        }
    }

    #[test]
    fn a_picture_that_stands_for_any_program_is_not_an_icon() {
        crate::collect::audio::prepare();
        assert!(picture(r"C:\Windows\explorer.exe").unwrap().is_some());
        assert!(picture(r"C:\Windows\System32\where.exe").unwrap().is_none());
        assert!(picture(r"C:\Nowhere\some-tool.exe").is_err());
    }

    #[test]
    #[ignore = "reads the icons of this PC's apps and running programs"]
    fn count_what_has_no_icon() {
        crate::collect::audio::prepare();
        let began = std::time::Instant::now();
        let apps = found().unwrap();
        println!(
            "{} apps listed in {} ms",
            apps.len(),
            began.elapsed().as_millis()
        );
        let mut counts = std::collections::BTreeMap::<&str, usize>::new();
        let mut bytes = 0;
        let began = std::time::Instant::now();
        for app in &apps {
            let reason = match picture(&format!(r"shell:AppsFolder\{}", app.id)) {
                Ok(Some(picture)) => {
                    bytes += picture.len();
                    "apps: icon"
                }
                Ok(None) => "apps: Windows has only its general picture",
                Err(_) => "apps: Windows gave an error",
            };
            *counts.entry(reason).or_default() += 1;
        }
        println!(
            "asked in {} ms, {} KB",
            began.elapsed().as_millis(),
            bytes / 1_024
        );
        let mut paths = crate::collect::processes::snapshot()
            .iter()
            .filter_map(|process| crate::collect::audio::process_path(process.id))
            .collect::<Vec<_>>();
        paths.sort();
        paths.dedup();
        for path in &paths {
            let reason = match (picture(path), entry(path, &title(path))) {
                (Ok(Some(_)), _) => "programs: icon in the file",
                (_, Some(id)) => match picture(&format!(r"shell:AppsFolder\{id}")) {
                    Ok(Some(_)) => "programs: icon of the app it belongs to",
                    _ => "programs: belongs to an app without an icon",
                },
                (Ok(None), None) if path.to_lowercase().starts_with(r"c:\windows") => {
                    "programs: no icon, part of Windows"
                }
                (Ok(None), None) => "programs: no icon anywhere",
                (Err(_), None) => "programs: the file was not read",
            };
            *counts.entry(reason).or_default() += 1;
        }
        for (reason, count) in counts {
            println!("{count} {reason}");
        }
    }

    #[test]
    fn program_names_read_like_names() {
        assert_eq!(program_name(r"C:\Apps\spotify.exe"), "Spotify");
        assert_eq!(program_name(r"C:\Apps\Discord.exe"), "Discord");
    }

    #[test]
    fn a_program_is_called_what_its_maker_calls_it() {
        crate::collect::audio::prepare();
        assert_ne!(title(r"C:\Windows\explorer.exe"), "Explorer");
        assert_eq!(title(r"C:\Nowhere\some-tool.exe"), "Some-tool");
    }
}
