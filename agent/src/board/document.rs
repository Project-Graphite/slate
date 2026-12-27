use super::catalog::{Catalog, Kind};
use super::edit::{self, Context, read_setting};
use super::model::{Board, COLUMNS, DROP_PAGE, Page, ROWS, Tile};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

const DOCK: f64 = 74.0;
const MARGIN: f64 = 14.0;
const GAP: f64 = 10.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Screen {
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub top: f64,
    pub grid_width: f64,
    pub grid_height: f64,
    pub room_width: f64,
    pub room_height: f64,
}

impl Screen {
    pub fn of(width: f64, height: f64) -> Screen {
        let (room_width, room_height) = area(width, height);
        Screen {
            width,
            height,
            left: MARGIN / width,
            top: MARGIN / height,
            grid_width: (room_width + GAP) / width,
            grid_height: (room_height + GAP) / height,
            room_width,
            room_height,
        }
    }
}

fn area(width: f64, height: f64) -> (f64, f64) {
    (width - 2.0 * MARGIN, height - DOCK - MARGIN)
}

pub fn places(tiles: &[Tile]) -> Value {
    tiles
        .iter()
        .map(|tile| {
            (
                tile.id.clone(),
                json!({"x": tile.x, "y": tile.y, "w": tile.w, "h": tile.h}),
            )
        })
        .collect()
}

fn arranged(page: &Page, (width, height): (f64, f64), catalog: &Catalog) -> Value {
    let arrangement = page.arrange(page.columns_for(width, height), catalog);
    json!({
        "columns": arrangement.columns,
        "rows": arrangement.rows,
        "row": page.row_height(&arrangement, height, GAP),
        "tiles": places(&arrangement.tiles),
    })
}

fn value_of(tile: &Tile, option: &Value) -> Value {
    let key = option["key"].as_str().unwrap_or_default();
    let stored = match key {
        "reading" => return tile.reading.clone().unwrap_or("CPU".to_owned()).into(),
        "minutes" => return tile.minutes.unwrap_or(25).to_string().into(),
        _ => tile.options.get(key),
    };
    if option["typed"].is_string() {
        return stored.cloned().unwrap_or_default().into();
    }
    let choices = option["choices"].as_array();
    stored
        .filter(|chosen| {
            choices.is_some_and(|choices| choices.iter().any(|choice| choice[0] == **chosen))
        })
        .map(|chosen| chosen.as_str().into())
        .or_else(|| choices.and_then(|choices| Some(choices.first()?[0].clone())))
        .unwrap_or_default()
}

fn values(tile: &Tile, kind: Option<&Kind>) -> Value {
    let mut values: Map<String, Value> = kind
        .into_iter()
        .flat_map(|kind| &kind.options)
        .filter(|option| option["choices"].is_array() || option["typed"].is_string())
        .filter(|option| option["many"] != true)
        .map(|option| {
            let key = option["key"].as_str().unwrap_or_default().to_owned();
            (key, value_of(tile, option))
        })
        .collect();
    values.insert("name".to_owned(), tile.name.clone().into());
    match tile.kind.as_str() {
        "NOTE" | "QUOTE" => {
            values.insert("note".to_owned(), tile.text.clone().into());
        }
        "STACK" => {
            let stacked: Vec<&str> = tile.stack.iter().map(|child| child.kind.as_str()).collect();
            values.insert("stack".to_owned(), stacked.into());
        }
        _ => {}
    }
    values.into()
}

fn title(tile: &Tile, kind: Option<&Kind>) -> String {
    if !tile.name.is_empty() {
        return tile.name.clone();
    }
    let Some(kind) = kind else {
        return tile.kind.clone();
    };
    if tile.kind == "STAT" || tile.kind == "GRAPH" {
        let reading = tile.reading.as_deref().unwrap_or("CPU");
        return kind.label("reading", reading).unwrap_or(reading).to_owned();
    }
    kind.title.clone()
}

fn icon<'a>(page: &'a Page, catalog: &'a Catalog) -> &'a str {
    if !page.icon.is_empty() {
        return &page.icon;
    }
    page.tiles
        .iter()
        .rev()
        .max_by_key(|tile| tile.w * tile.h)
        .and_then(|tile| catalog.kind(&tile.kind))
        .map_or("dashboard", |kind| &kind.icon)
}

pub struct Shown<'a> {
    pub board: &'a Board,
    pub screen: &'a Screen,
    pub shown: &'a str,
    pub undo: bool,
    pub redo: bool,
    pub ready: Option<&'a Value>,
    pub lacks: &'a [String],
}

pub fn document(shown: &Shown, context: &Context) -> Value {
    let catalog = context.catalog;
    let board = shown.board;
    let screen = shown.screen;
    let areas: Vec<(f64, f64)> = std::iter::once((screen.room_width, screen.room_height))
        .chain(
            catalog
                .sizes
                .iter()
                .map(|size| area(size.width, size.height)),
        )
        .collect();
    let sizes: Vec<Value> = std::iter::once(("This device", screen.width, screen.height))
        .chain(
            catalog
                .sizes
                .iter()
                .map(|size| (size.name.as_str(), size.width, size.height)),
        )
        .zip(&areas)
        .map(|((name, width, height), area)| {
            json!({"name": name, "width": width, "height": height, "areaWidth": area.0 + GAP, "areaHeight": area.1 + GAP})
        })
        .collect();
    let pages: Vec<Value> = board
        .pages
        .iter()
        .map(|page| {
            let tiles: Vec<Value> = page
                .tiles
                .iter()
                .map(|tile| {
                    let kind = catalog.kind(&tile.kind);
                    let mut shown = json!({
                        "id": tile.id,
                        "kind": tile.kind,
                        "x": tile.x,
                        "y": tile.y,
                        "w": tile.w,
                        "h": tile.h,
                        "title": title(tile, kind),
                        "values": values(tile, kind),
                    });
                    if tile.kind == "KEYS" || tile.kind == "APP_KEYS" {
                        shown["keys"] = tile.keys.clone().into();
                    }
                    shown
                })
                .collect();
            json!({
                "id": page.id,
                "name": page.name,
                "icon": icon(page, catalog),
                "columns": page.columns,
                "rows": page.rows,
                "look": page.look,
                "own": !page.fitted.is_empty(),
                "fits": areas.iter().map(|area| arranged(page, *area, catalog)).collect::<Vec<_>>(),
                "tiles": tiles,
            })
        })
        .collect();
    let settings: Vec<Value> = catalog
        .settings
        .iter()
        .filter(|setting| !shown.lacks.contains(&setting.key))
        .map(|setting| {
            let mut shown = json!(setting);
            shown["value"] = read_setting(catalog, &board.preferences, &setting.key).into();
            shown
        })
        .collect();
    let templates: Vec<Value> = catalog
        .templates
        .iter()
        .filter_map(|template| {
            let page = edit::template_page(template, context)?;
            Some(json!({
                "id": template.id,
                "title": template.title,
                "about": template.about,
                "tiles": page.tiles.iter().map(|tile| [tile.x, tile.y, tile.w, tile.h]).collect::<Vec<_>>(),
            }))
        })
        .collect();
    json!({
        "columns": COLUMNS,
        "rows": ROWS,
        "screen": {"width": screen.width, "height": screen.height},
        "grid": {"left": screen.left, "top": screen.top, "width": screen.grid_width, "height": screen.grid_height},
        "sizes": sizes,
        "shown": shown.shown,
        "undo": shown.undo,
        "redo": shown.redo,
        "pages": pages,
        "settings": settings,
        "home": board.pages.get(board.home()).map(|page| &page.id),
        "dropped": board.preference(DROP_PAGE),
        "wallpaper": board.preference("wallpaper"),
        "aodOwn": board.preference("aodOwn"),
        "locked": board.preferences.get("locked") == Some(&true.into()),
        "layouts": board.saved.iter().map(|layout| &layout.name).collect::<Vec<_>>(),
        "templates": templates,
        "catalogue": shown.ready.map_or_else(|| json!(catalog.ready), Value::clone),
    })
}

pub fn common(catalog: &Catalog, off: &Value, mods: &Value) -> Value {
    let off = |list: &str, wanted: &Option<String>| {
        wanted.as_ref().is_some_and(|wanted| {
            off[list]
                .as_array()
                .is_some_and(|off| off.iter().any(|one| one == wanted.as_str()))
        })
    };
    let kinds: Vec<Value> = catalog
        .kinds
        .iter()
        .map(|kind| {
            json!({
                "kind": kind.kind,
                "off": off("topics", &kind.topic) || off("actions", &kind.action),
                "title": kind.title,
                "uses": kind.uses,
                "about": kind.about,
                "group": kind.group,
                "icon": kind.icon,
                "minWidth": kind.min_width,
                "minHeight": kind.min_height,
                "keys": kind.keys,
                "sets": kind.sets,
                "options": kind.options,
            })
        })
        .collect();
    let looks: Vec<Value> = catalog
        .settings
        .iter()
        .filter(|setting| setting.typed.is_none() && catalog.looks.contains(&setting.key))
        .map(|setting| {
            let mut choices = vec![(String::new(), "As everywhere".to_owned())];
            choices.extend(setting.choices.clone());
            let pieces = setting
                .sets
                .values()
                .flat_map(|set| set.keys())
                .collect::<std::collections::BTreeSet<_>>();
            json!({"key": setting.key, "title": setting.title, "choices": choices, "pieces": pieces})
        })
        .collect();
    let sets: Vec<Value> = catalog
        .sets
        .iter()
        .map(|set| json!([set.id, set.name]))
        .collect();
    json!({
        "kinds": kinds,
        "mods": mods["mods"],
        "looks": looks,
        "sets": sets,
        "icons": catalog.icons,
    })
}
