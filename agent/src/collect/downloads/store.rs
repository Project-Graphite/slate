use super::{Found, Open, SELDOM, Source, Stage};
use crate::apps;
use crate::server::now_ms;
use crate::wait::until;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;
use windows::Win32::System::WinRT::RoActivateInstance;
use windows::core::{
    AbiType, GUID, HRESULT, HSTRING, IInspectable, IInspectable_Vtbl, Interface, Result,
    RuntimeType,
};

pub const NAME: &str = "Microsoft Store";
const CLASS: &str = "Windows.ApplicationModel.Store.Preview.InstallControl.AppInstallManager";
const MANAGER: GUID = GUID::from_u128(0x9353e170_8441_4b45_bd72_7c2fa925beee);
const ANSWER: Duration = Duration::from_secs(5);
const PENDING: i32 = 0;
const DOWNLOADING: i32 = 3;
const RESTORING: i32 = 4;
const INSTALLING: i32 = 5;
const PAUSED: i32 = 8;
const FAILED: i32 = 9;

static SWITCHED: AtomicBool = AtomicBool::new(false);

type Names = Arc<Mutex<HashMap<String, String>>>;
type Raw = *mut c_void;
type Get<T> = unsafe extern "system" fn(Raw, *mut T) -> HRESULT;
type Tell = unsafe extern "system" fn(Raw, Raw) -> HRESULT;

#[repr(C)]
struct ManagerTable {
    base: IInspectable_Vtbl,
    items: Get<Raw>,
    cancel: Tell,
    pause: Tell,
    restart: Tell,
}

#[repr(C)]
struct ListTable {
    base: IInspectable_Vtbl,
    at: unsafe extern "system" fn(Raw, u32, *mut Raw) -> HRESULT,
    size: Get<u32>,
}

#[repr(C)]
struct ItemTable {
    base: IInspectable_Vtbl,
    product: Get<AbiType<HSTRING>>,
    family: Get<AbiType<HSTRING>>,
    unused: [usize; 2],
    status: Get<Raw>,
}

#[repr(C)]
struct StatusTable {
    base: IInspectable_Vtbl,
    state: Get<i32>,
    full: Get<u64>,
    have: Get<u64>,
}

unsafe fn table<T>(of: &IInspectable) -> &T {
    unsafe { &**of.as_raw().cast::<*const T>() }
}

unsafe fn get<T: RuntimeType>(of: &IInspectable, call: Get<AbiType<T>>) -> Result<T> {
    unsafe {
        let mut found = std::mem::zeroed();
        call(of.as_raw(), &mut found).ok()?;
        T::from_abi(found)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Item {
    product: String,
    family: String,
    state: i32,
    have: u64,
    full: u64,
}

struct Manager(IInspectable);

impl Manager {
    fn open() -> Result<Self> {
        let mut raw = std::ptr::null_mut();
        unsafe {
            RoActivateInstance(&HSTRING::from(CLASS))?
                .query(&MANAGER, &mut raw)
                .ok()?;
            Ok(Self(IInspectable::from_raw(raw)))
        }
    }

    fn items(&self) -> Result<Vec<Item>> {
        unsafe {
            let list = get::<IInspectable>(&self.0, table::<ManagerTable>(&self.0).items)?;
            let entries = table::<ListTable>(&list);
            (0..get(&list, entries.size)?)
                .map(|at| {
                    let mut raw = std::ptr::null_mut();
                    (entries.at)(list.as_raw(), at, &mut raw).ok()?;
                    let item = IInspectable::from_raw(raw);
                    let about = table::<ItemTable>(&item);
                    let status = get::<IInspectable>(&item, about.status)?;
                    let now = table::<StatusTable>(&status);
                    Ok(Item {
                        product: get::<HSTRING>(&item, about.product)?.to_string(),
                        family: get::<HSTRING>(&item, about.family)?.to_string(),
                        state: get(&status, now.state)?,
                        have: get(&status, now.have)?,
                        full: get(&status, now.full)?,
                    })
                })
                .collect()
        }
    }

    fn tell(&self, product: &str, pause: bool) -> Result<()> {
        let product = HSTRING::from(product);
        unsafe {
            let calls = table::<ManagerTable>(&self.0);
            (if pause { calls.pause } else { calls.restart })(
                self.0.as_raw(),
                std::mem::transmute_copy(&product),
            )
        }
        .ok()
    }
}

#[derive(Default)]
pub struct Store {
    last: Vec<Item>,
    asked: Option<Instant>,
    moved: HashSet<String>,
    names: Names,
}

impl Store {
    pub fn read(&mut self) -> Vec<Found> {
        let rests = |item: &Item| stage(item.state).is_none_or(|stage| !stage.moves());
        if SWITCHED.swap(false, Ordering::Relaxed)
            || self.asked.is_none_or(|at| at.elapsed() >= SELDOM)
            || !self.last.iter().all(rests)
        {
            self.asked = Some(Instant::now());
            if let Ok(items) = Manager::open().and_then(|manager| manager.items()) {
                self.last = items;
            }
        }
        self.look(self.last.clone(), now_ms(), |item, names| {
            title(&item.family).unwrap_or_else(|| looked_up(item, names))
        })
    }

    fn look(
        &mut self,
        items: Vec<Item>,
        now: u64,
        name: impl Fn(&Item, &Names) -> String,
    ) -> Vec<Found> {
        let staged = items
            .iter()
            .map(|item| Some((item, stage(item.state)?)))
            .collect::<Vec<_>>();
        let busy = staged.iter().flatten().any(|(_, stage)| stage.moves());
        staged
            .into_iter()
            .flatten()
            .filter_map(|(item, stage)| {
                if stage.moves() {
                    self.moved.insert(item.product.clone());
                }
                let shows = match item.state {
                    PENDING => busy,
                    FAILED => self.moved.contains(&item.product),
                    _ => stage.moves() || item.have > 0 || self.moved.contains(&item.product),
                };
                shows.then(|| Found {
                    id: format!("store:{}", item.product),
                    name: name(item, &self.names),
                    from: NAME.to_owned(),
                    source: Source::Store,
                    stage,
                    have: if stage == Stage::Installing {
                        0
                    } else {
                        item.have
                    },
                    full: if stage == Stage::Installing || item.full < 2 {
                        0
                    } else {
                        item.full
                    },
                    at: now,
                    rate: None,
                    why: "",
                    open: Open::App(item.family.clone()),
                })
            })
            .collect()
    }
}

pub fn ended(found: &Found) -> Option<Found> {
    let Open::App(family) = &found.open else {
        return None;
    };
    (found.stage == Stage::Installing || found.full > 0 && found.have >= found.full)
        .then(|| app(family))?
        .map(|id| Found {
            stage: Stage::Done,
            open: Open::App(id),
            ..found.clone()
        })
}

pub fn switch(products: &[String], pause: bool) -> std::result::Result<(), String> {
    let refused = || {
        format!(
            "The {NAME} did not {} it",
            if pause { "pause" } else { "resume" }
        )
    };
    let manager = Manager::open().map_err(|_| refused())?;
    SWITCHED.store(true, Ordering::Relaxed);
    for product in products {
        manager.tell(product, pause).map_err(|_| refused())?;
    }
    until(ANSWER, || {
        manager.items().is_ok_and(|items| {
            items
                .iter()
                .filter(|item| products.contains(&item.product))
                .all(|item| (item.state == PAUSED) == pause)
        })
    })
    .then_some(())
    .ok_or_else(refused)
}

fn stage(state: i32) -> Option<Stage> {
    Some(match state {
        PENDING | 11 | 12 => Stage::Waiting,
        1 | 2 => Stage::Preparing,
        DOWNLOADING => Stage::Downloading,
        RESTORING | INSTALLING => Stage::Installing,
        PAUSED | 10 => Stage::Paused,
        FAILED => Stage::Failed,
        _ => return None,
    })
}

fn app(family: &str) -> Option<String> {
    find(&apps::list().ok()?, family, "id")
}

fn title(family: &str) -> Option<String> {
    find(&apps::known().ok()?, family, "name")
}

fn find(apps: &Value, family: &str, key: &str) -> Option<String> {
    apps.as_array()?.iter().find(|app| {
        app["id"]
            .as_str()
            .and_then(|id| id.split_once('!'))
            .is_some_and(|(package, _)| package == family)
    })?[key]
        .as_str()
        .map(str::to_owned)
}

fn looked_up(item: &Item, names: &Names) -> String {
    let mut known = names.lock().unwrap();
    if let Some(name) = known.get(&item.product) {
        return name.clone();
    }
    let plain = plain(&item.family);
    known.insert(item.product.clone(), plain.clone());
    drop(known);
    let (names, product) = (names.clone(), item.product.clone());
    thread::spawn(move || {
        if let Some(name) = listed(&product) {
            names.lock().unwrap().insert(product, name);
        }
    });
    plain
}

fn listed(product: &str) -> Option<String> {
    let web: Agent = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent("Slate")
        .build()
        .into();
    let found: Value = web
        .get("https://displaycatalog.mp.microsoft.com/v7.0/products")
        .query_pairs([
            ("bigIds", product),
            ("market", "US"),
            ("languages", "en-us"),
        ])
        .call()
        .ok()?
        .body_mut()
        .read_json()
        .ok()?;
    found["Products"][0]["LocalizedProperties"][0]["ProductTitle"]
        .as_str()
        .map(str::to_owned)
}

fn plain(family: &str) -> String {
    let package = family
        .rsplit_once('_')
        .map_or(family, |(package, _)| package);
    let mut name = String::new();
    for letter in package.rsplit('.').next().unwrap_or(package).chars() {
        if letter.is_uppercase() && name.ends_with(|last: char| last.is_lowercase()) {
            name.push(' ');
        }
        name.push(letter);
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(product: &str, state: i32, have: u64, full: u64) -> Item {
        Item {
            product: product.to_owned(),
            family: format!("Maker.{product}App_abc"),
            state,
            have,
            full,
        }
    }

    fn shown(store: &mut Store, items: &[Item]) -> Vec<(String, Stage)> {
        store
            .look(items.to_vec(), 0, |item, _| item.product.clone())
            .into_iter()
            .map(|found| (found.name, found.stage))
            .collect()
    }

    #[test]
    fn updates_that_wait_for_nobody_are_left_out() {
        let mut store = Store::default();
        let resting = [
            item("a", 13, 0, 1),
            item("b", PENDING, 0, 1),
            item("c", FAILED, 0, 1),
            item("d", PAUSED, 0, 1),
        ];
        assert!(shown(&mut store, &resting).is_empty());
        assert_eq!(
            shown(
                &mut store,
                &[item("a", DOWNLOADING, 3, 9), item("b", PENDING, 0, 1)]
            ),
            [
                ("a".to_owned(), Stage::Downloading),
                ("b".to_owned(), Stage::Waiting)
            ]
        );
        assert_eq!(
            shown(
                &mut store,
                &[item("a", FAILED, 3, 9), item("c", FAILED, 0, 1)]
            ),
            [("a".to_owned(), Stage::Failed)]
        );
        assert_eq!(
            shown(
                &mut store,
                &[item("a", PAUSED, 0, 1), item("e", PAUSED, 2, 9)]
            ),
            [
                ("a".to_owned(), Stage::Paused),
                ("e".to_owned(), Stage::Paused)
            ]
        );
    }

    #[test]
    fn an_app_is_named_by_its_package_until_its_name_is_known() {
        assert_eq!(
            plain("SpotifyAB.SpotifyMusic_zpdnekdrzrea0"),
            "Spotify Music"
        );
        assert_eq!(plain("Plain"), "Plain");
        let apps = json!([{"id": "Maker.One_abc!App", "name": "One"}]);
        assert_eq!(find(&apps, "Maker.One_abc", "name").as_deref(), Some("One"));
        assert_eq!(find(&apps, "Maker.On", "name"), None);
    }

    #[test]
    #[ignore = "asks the Microsoft Store of this PC what it is installing"]
    fn show_the_store() {
        crate::collect::audio::prepare();
        for item in Manager::open().unwrap().items().unwrap() {
            println!("{} {} of {}", item.state, item.have, item.full);
        }
    }
}
