use super::catalog::{Catalog, Setting, Template};
use super::document::places;
use super::model::{Board, DROP_PAGE, Layout, Page, ROWS, Tile, new_id};
use crate::apps::web_links;
use crate::keys;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const STACK_LIMIT: usize = 12;
const GONE: &str = "That is no longer on the board";
const NO_FIT: &str = "It does not fit there";
pub const LOCKED: &str = "The layout is locked. Unlock it in the device settings";
const NO_WIDGET: &str = "This widget is unavailable on this device";
const NO_CHOICE: &str = "Choose an option from the list";

pub struct Context<'a> {
    pub catalog: &'a Catalog,
    pub has: &'a HashSet<String>,
    pub phone: bool,
}

pub struct App {
    pub id: String,
    pub name: String,
}

fn content(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        _ => None,
    }
}

fn text(op: &Value, key: &str) -> Result<String, String> {
    content(&op[key]).ok_or_else(|| format!("The change is missing its {key}"))
}

fn number(op: &Value, key: &str) -> Result<i64, String> {
    text(op, key)?
        .parse()
        .map_err(|_| format!("The change is missing its {key}"))
}

impl Board {
    fn page(&self, id: &str) -> Result<&Page, String> {
        self.pages
            .iter()
            .find(|page| page.id == id)
            .ok_or_else(|| GONE.to_owned())
    }

    fn update(&mut self, next: Page) {
        if let Some(page) = self.pages.iter_mut().find(|page| page.id == next.id) {
            *page = next;
        }
    }

    fn insert(&mut self, page: Page, after: &str) {
        let at = self
            .pages
            .iter()
            .position(|known| known.id == after)
            .map_or(self.pages.len(), |at| at + 1);
        self.pages.insert(at, page);
    }

    fn blank(&self, name: String, after: &str) -> Result<Page, String> {
        let near = self.page(after)?;
        Ok(Page {
            id: new_id(),
            name,
            columns: near.columns,
            rows: near.rows,
            ..Page::default()
        })
    }

    fn place(
        &mut self,
        kind: &str,
        name: &str,
        on: &str,
        size: Option<(i64, i64)>,
        catalog: &Catalog,
        made: impl Fn(Tile) -> Tile,
    ) -> Result<(), String> {
        let title = &catalog.kind(kind).ok_or(NO_WIDGET)?.title;
        let page = self.page(on)?;
        let room = |page: &Page| match size {
            Some(size) => page.room_of(kind, size, catalog),
            None => page.room_for(kind, catalog),
        };
        match room(page) {
            Some(room) => self.update(page.with(made(room))),
            None => {
                let name = if name.is_empty() { title } else { name };
                let mut blank = self.blank(name.to_owned(), on)?;
                blank.tiles = room(&blank).map(made).into_iter().collect();
                self.insert(blank, on);
            }
        }
        Ok(())
    }

    fn tile_mut(&mut self, id: &str) -> Result<&mut Tile, String> {
        for tile in self.pages.iter_mut().flat_map(|page| &mut page.tiles) {
            if tile.id == id {
                return Ok(tile);
            }
            if let Some(child) = tile.stack.iter_mut().find(|child| child.id == id) {
                return Ok(child);
            }
        }
        Err(GONE.to_owned())
    }
}

fn met(needs: &[impl AsRef<str>], has: &HashSet<String>) -> bool {
    needs.is_empty() || needs.iter().any(|need| has.contains(need.as_ref()))
}

fn key_needs(action: &Value) -> Vec<&'static str> {
    let act = action["act"].as_str().unwrap_or_default();
    match action["type"].as_str().unwrap_or_default() {
        "sonar-mute" | "sonar-swap" => vec!["sonar"],
        "do" if act.starts_with("capture.") => vec!["nvidia"],
        "do" if act.starts_with("discord.") => vec!["discord"],
        "app" if action["id"] == "Spotify" => vec!["spotify"],
        _ => Vec::new(),
    }
}

fn installed(key: &Value, apps: Option<&[App]>) -> bool {
    let (Some(wanted), Some(apps)) = (
        key["action"]["id"]
            .as_str()
            .filter(|_| key["action"]["type"] == "app"),
        apps,
    ) else {
        return true;
    };
    let wanted = wanted.to_lowercase();
    let label = key["label"].as_str().unwrap_or_default().to_lowercase();
    apps.iter()
        .any(|app| app.id.to_lowercase().contains(&wanted) || app.name.to_lowercase() == label)
}

fn suited(mut page: Page, context: &Context, apps: Option<&[App]>) -> Option<Page> {
    page.tiles.retain_mut(|tile| {
        let wants = context
            .catalog
            .kind(&tile.kind)
            .map_or(&[][..], |kind| &kind.wants);
        if !met(wants, context.has) {
            return false;
        }
        if tile.kind != "KEYS" || tile.keys.is_empty() {
            return true;
        }
        tile.keys
            .retain(|key| met(&key_needs(&key["action"]), context.has) && installed(key, apps));
        !tile.keys.is_empty()
    });
    (!page.tiles.is_empty()).then_some(page)
}

fn fresh(tiles: &[Tile], catalog: &Catalog) -> Vec<Tile> {
    tiles
        .iter()
        .map(|tile| {
            let mut tile = tile.renewed();
            tile.renew_keys();
            tile
        })
        .map(|tile| {
            let mut page = Page {
                tiles: vec![tile],
                ..Page::default()
            };
            catalog.size(&mut page);
            page.tiles.remove(0)
        })
        .collect()
}

pub fn template_page(template: &Template, context: &Context) -> Option<Page> {
    if !met(&template.needs, context.has) {
        return None;
    }
    let page = Page {
        id: new_id(),
        name: template.title.clone(),
        icon: template.icon.clone(),
        tiles: fresh(&template.tiles, context.catalog),
        columns: super::model::COLUMNS,
        rows: ROWS,
        ..Page::default()
    };
    suited(page, context, None)
}

pub fn default_pages(context: &Context, apps: Option<&[App]>) -> Vec<Page> {
    let defaults = &context.catalog.defaults;
    let pages = if context.phone {
        &defaults.phone
    } else {
        &defaults.wide
    };
    pages
        .iter()
        .filter_map(|page| {
            let mut page = page.clone();
            page.id = new_id();
            page.tiles = fresh(&page.tiles, context.catalog);
            suited(page, context, apps)
        })
        .collect()
}

fn nearest(choices: &[(String, String)], value: String) -> String {
    let Ok(wanted) = value.parse::<i64>() else {
        return value;
    };
    choices
        .iter()
        .filter_map(|(id, _)| id.parse::<i64>().ok())
        .filter(|step| (*step == 0) == (wanted == 0))
        .min_by_key(|step| (step - wanted).abs())
        .map_or(value, |step| step.to_string())
}

pub fn read_setting(catalog: &Catalog, preferences: &Map<String, Value>, key: &str) -> String {
    let Some(setting) = catalog.setting(key) else {
        return stored(catalog, preferences, key);
    };
    if setting.sets.is_empty() {
        return nearest(&setting.choices, stored(catalog, preferences, key));
    }
    setting
        .choices
        .iter()
        .find(|(id, _)| {
            setting.sets.get(id).is_some_and(|sets| {
                sets.iter()
                    .all(|(piece, value)| stored(catalog, preferences, piece) == *value)
            })
        })
        .map_or_else(String::new, |(id, _)| id.clone())
}

pub fn read_pieces(
    catalog: &Catalog,
    preferences: &Map<String, Value>,
) -> BTreeMap<String, String> {
    catalog
        .settings
        .iter()
        .flat_map(|setting| setting.sets.values())
        .flat_map(BTreeMap::keys)
        .map(|piece| (piece.clone(), stored(catalog, preferences, piece)))
        .collect()
}

fn stored(catalog: &Catalog, preferences: &Map<String, Value>, key: &str) -> String {
    if key == "black" {
        let theme = preferences
            .get("theme")
            .and_then(Value::as_str)
            .unwrap_or("DARK");
        return if theme == "DARK" {
            preferences
                .get("black")
                .and_then(Value::as_bool)
                .unwrap_or(true)
                .to_string()
        } else {
            theme.to_lowercase()
        };
    }
    let nested =
        |map: &Map<String, Value>| map.get("units").and_then(|units| units.get(key)).cloned();
    preferences
        .get(key)
        .cloned()
        .or_else(|| nested(preferences))
        .or_else(|| catalog.preferences.get(key).cloned())
        .or_else(|| nested(&catalog.preferences))
        .as_ref()
        .and_then(content)
        .unwrap_or_default()
}

pub fn accepts(setting: &Setting, value: &str) -> bool {
    setting.typed.is_some() || setting.choices.iter().any(|choice| choice.0 == value)
}

fn write_setting(
    catalog: &Catalog,
    preferences: &mut Map<String, Value>,
    key: &str,
    value: &str,
) -> Result<(), String> {
    if key == "black" {
        if let Ok(black) = value.parse::<bool>() {
            preferences.remove("theme");
            preferences.insert("black".to_owned(), black.into());
        } else {
            preferences.insert("theme".to_owned(), value.to_uppercase().into());
        }
        return Ok(());
    }
    let own = catalog.preferences.get(key);
    let Some(shape) = own.or_else(|| catalog.preferences.get("units")?.get(key)) else {
        return Err("That setting does not exist on this device".to_owned());
    };
    let written: Value = match shape {
        Value::Bool(_) => (value == "true").into(),
        Value::Number(_) => value
            .parse::<i64>()
            .map_err(|_| NO_CHOICE.to_owned())?
            .into(),
        _ => value.trim().into(),
    };
    if own.is_some() {
        preferences.insert(key.to_owned(), written);
    } else {
        preferences
            .entry("units".to_owned())
            .or_insert_with(|| json!({}))[key] = written;
    }
    Ok(())
}

fn set(
    catalog: &Catalog,
    preferences: &mut Map<String, Value>,
    key: &str,
    value: &str,
) -> Result<(), String> {
    let known = catalog
        .setting(key)
        .filter(|setting| accepts(setting, value));
    if let Some(sets) = known.and_then(|setting| setting.sets.get(value)) {
        return sets
            .iter()
            .try_for_each(|(piece, value)| write_setting(catalog, preferences, piece, value));
    }
    let piece = || {
        catalog
            .settings
            .iter()
            .flat_map(|setting| setting.sets.values())
            .any(|sets| sets.get(key).is_some_and(|one| one == value))
    };
    if known.is_none() && !piece() {
        return Err("That setting does not exist on this device".to_owned());
    }
    write_setting(catalog, preferences, key, value)
}

fn restacked(known: &[Tile], value: &Value, catalog: &Catalog) -> Result<Vec<Tile>, String> {
    let names: Vec<&str> = value
        .as_array()
        .ok_or("Choose widgets from the list")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if names.len() > STACK_LIMIT {
        return Err(format!("A stack can hold up to {STACK_LIMIT} widgets"));
    }
    let mut left = known.to_vec();
    names
        .into_iter()
        .map(|name| {
            if name == "STACK" || catalog.kind(name).is_none() {
                return Err(NO_WIDGET.to_owned());
            }
            Ok(match left.iter().position(|tile| tile.kind == name) {
                Some(at) => left.remove(at),
                None => catalog.tile(name, 0, 0),
            })
        })
        .collect()
}

fn change(tile: &mut Tile, key: &str, value: &Value, catalog: &Catalog) -> Result<(), String> {
    if key == "stack" && tile.kind == "STACK" {
        tile.stack = restacked(&tile.stack, value, catalog)?;
        return Ok(());
    }
    let chosen = content(value).ok_or(NO_CHOICE)?;
    match key {
        "name" => tile.name = chosen.trim().to_owned(),
        "note" if tile.kind == "NOTE" || tile.kind == "QUOTE" => tile.text = chosen,
        _ => {
            if !catalog
                .kind(&tile.kind)
                .is_some_and(|kind| kind.offers(key, &chosen))
            {
                return Err(NO_CHOICE.to_owned());
            }
            match key {
                "reading" => tile.reading = Some(chosen),
                "minutes" => tile.minutes = Some(chosen.parse().map_err(|_| NO_CHOICE.to_owned())?),
                _ => {
                    tile.options.insert(key.to_owned(), chosen);
                }
            }
        }
    }
    Ok(())
}

pub fn complete(action: &Value) -> bool {
    let has = |key: &str| action[key].is_string();
    match action["type"].as_str().unwrap_or_default() {
        "app" => has("id"),
        "link" => has("url"),
        "keys" | "hold" => has("keys"),
        "system" | "media" | "tool" => has("what"),
        "sonar-mute" => has("channel"),
        "sonar-swap" | "mute" => has("side"),
        "command" => has("name"),
        "page" => has("page"),
        "do" => has("act"),
        "text" => has("text"),
        "steps" => action["steps"]
            .as_array()
            .is_some_and(|steps| steps.iter().all(|step| complete(&step["action"]))),
        "toggle" => {
            complete(&action["on"])
                && complete(&action["off"])
                && (action["back"].is_null() || action["back"].is_u64())
        }
        "folder" => action["keys"]
            .as_array()
            .is_some_and(|keys| keys.iter().all(whole)),
        _ => false,
    }
}

fn whole(key: &Value) -> bool {
    key["label"].is_string()
        && complete(&key["action"])
        && (key["held"].is_null() || complete(&key["held"]))
}

fn moved<T>(list: &mut Vec<T>, from: usize, to: i64) {
    let item = list.remove(from);
    list.insert(to.clamp(0, list.len() as i64) as usize, item);
}

fn customised(own: &mut Vec<Value>, set: &str, catalog: &Catalog) {
    let in_set = |key: &Value| key["set"].as_str().unwrap_or_default() == set;
    if own.iter().any(in_set) {
        return;
    }
    let ready = |id: &str| catalog.sets.iter().find(|known| known.id == id);
    for key in ready(set)
        .or_else(|| ready(""))
        .into_iter()
        .flat_map(|known| &known.keys)
    {
        let mut key = key.clone();
        key["id"] = new_id().into();
        key["set"] = set.into();
        own.push(key);
    }
}

pub fn apply(board: &Board, op: &Value, context: &Context) -> Result<Board, String> {
    let catalog = context.catalog;
    let kind = text(op, "op")?;
    if board.preferences.get("locked") == Some(&true.into())
        && !matches!(kind.as_str(), "setting" | "settings")
    {
        return Err(LOCKED.to_owned());
    }
    let mut next = board.clone();
    match kind.as_str() {
        "setting" => set(
            catalog,
            &mut next.preferences,
            &text(op, "key")?,
            &text(op, "value")?,
        )?,
        "settings" => {
            for (key, value) in op["values"]
                .as_object()
                .ok_or("The change is missing its values")?
            {
                let value = content(value).ok_or(NO_CHOICE)?;
                set(catalog, &mut next.preferences, key, &value)?;
            }
        }
        "option" => change(
            next.tile_mut(&text(op, "tile")?)?,
            &text(op, "key")?,
            &op["value"],
            catalog,
        )?,
        "add" => next.place(
            &text(op, "kind")?,
            "",
            &text(op, "page")?,
            number(op, "w").ok().zip(number(op, "h").ok()),
            catalog,
            |mut tile| {
                if let Some(widget) = op["widget"].as_str() {
                    tile.options.insert("widget".to_owned(), widget.to_owned());
                }
                tile
            },
        )?,
        "move" | "resize" => {
            let home = board.page(&text(op, "page")?)?;
            let columns =
                number(op, "columns").map_or(home.columns, |columns| columns.clamp(2, 20));
            let page = home.fit(columns, catalog);
            let id = text(op, "tile")?;
            let tile = page.tiles.iter().find(|tile| tile.id == id).ok_or(GONE)?;
            let wanted = if kind == "move" {
                Tile {
                    x: number(op, "x")?,
                    y: number(op, "y")?,
                    ..tile.clone()
                }
            } else {
                Tile {
                    w: number(op, "w")?,
                    h: number(op, "h")?,
                    ..tile.clone()
                }
            };
            let edited = if op["push"] == true {
                page.making_room(&wanted, catalog)
            } else if kind == "move" {
                page.moved(tile, wanted.x, wanted.y, catalog)
            } else {
                page.put(&[wanted], catalog)
            };
            next.update(home.keep(edited.ok_or(NO_FIT)?));
        }
        "page.arrange" => {
            let mut page = board.page(&text(op, "page")?)?.clone();
            page.fitted.clear();
            next.update(page);
        }
        "delete" => {
            let mut page = board.page(&text(op, "page")?)?.clone();
            let id = text(op, "tile")?;
            page.tiles.retain(|tile| tile.id != id);
            next.update(page);
        }
        "page.add" => {
            let after = text(op, "after")?;
            let page = board.blank(text(op, "name")?, &after)?;
            next.insert(page, &after);
        }
        "page.rename" => {
            let mut page = board.page(&text(op, "page")?)?.clone();
            page.name = text(op, "name")?.trim().to_owned();
            if page.name.is_empty() {
                return Err("Give the page a name".to_owned());
            }
            next.update(page);
        }
        "page.icon" => {
            let mut page = board.page(&text(op, "page")?)?.clone();
            page.icon = text(op, "icon")?;
            next.update(page);
        }
        "page.move" => {
            let id = board.page(&text(op, "page")?)?.id.clone();
            let from = board
                .pages
                .iter()
                .position(|page| page.id == id)
                .ok_or(GONE)?;
            moved(&mut next.pages, from, number(op, "to")?);
        }
        "page.duplicate" => {
            let page = board.page(&text(op, "page")?)?;
            next.insert(page.duplicate(format!("{} copy", page.name)), &page.id);
        }
        "reset" => next.pages = default_pages(context, None),
        "page.template" => {
            let id = text(op, "template")?;
            let template = catalog
                .templates
                .iter()
                .find(|template| template.id == id)
                .ok_or("This page is unavailable on this device")?;
            let page = template_page(template, context)
                .ok_or("This PC lacks a feature required by this page")?;
            let after = board.page(&text(op, "after")?)?;
            next.insert(page, &after.id);
        }
        "page.look" => {
            let mut page = board.page(&text(op, "page")?)?.clone();
            let key = text(op, "key")?;
            let value = text(op, "value")?;
            let known = catalog
                .setting(&key)
                .filter(|_| catalog.looks.contains(&key))
                .filter(|setting| value.is_empty() || accepts(setting, &value));
            if known.is_none() && key != "wallpaper" {
                return Err(NO_CHOICE.to_owned());
            }
            for sets in known.iter().flat_map(|setting| setting.sets.values()) {
                page.look.retain(|piece, _| !sets.contains_key(piece));
            }
            if value.is_empty() {
                page.look.remove(&key);
            } else {
                page.look.insert(key, value);
            }
            next.update(page);
        }
        "page.grid" => {
            let page = board.page(&text(op, "page")?)?;
            let columns = number(op, "columns")?.clamp(4, 20);
            let rows = number(op, "rows")?.clamp(ROWS, 12);
            next.update(page.sized(columns, rows, catalog).ok_or(NO_FIT)?);
        }
        "page.home" => {
            let id = board.page(&text(op, "page")?)?.id.clone();
            next.preferences.insert("homePage".to_owned(), id.into());
        }
        "page.drop" => {
            let page = board.page(&text(op, "page")?)?;
            if board.pages[board.home()].id == page.id {
                return Err("The home page stays in the dock".to_owned());
            }
            let id = if op["on"] == true { &page.id } else { "" };
            next.preferences.insert(DROP_PAGE.to_owned(), id.into());
        }
        "wallpaper" | "aodOwn" => {
            next.preferences
                .insert(text(op, "op")?, text(op, "value")?.into());
        }
        "tile.copy" => {
            let id = text(op, "tile")?;
            let tile = board.tiles().find(|tile| tile.id == id).ok_or(GONE)?;
            next.place(
                &tile.kind,
                &tile.name,
                &text(op, "page")?,
                None,
                catalog,
                |room| {
                    let mut copy = tile.renewed();
                    (copy.x, copy.y, copy.w, copy.h) = (room.x, room.y, room.w, room.h);
                    copy.renew_keys();
                    copy
                },
            )?;
        }
        "layout.save" => {
            let name = text(op, "name")?.trim().to_owned();
            if name.is_empty() {
                return Err("Give the layout a name".to_owned());
            }
            next.saved.retain(|layout| layout.name != name);
            next.saved.push(Layout {
                name,
                pages: board.pages.clone(),
                ..Layout::default()
            });
        }
        "layout.use" => {
            let name = text(op, "name")?;
            let layout = board
                .saved
                .iter()
                .find(|layout| layout.name == name)
                .ok_or(GONE)?;
            next.pages.clone_from(&layout.pages);
        }
        "layout.delete" => {
            let name = text(op, "name")?;
            next.saved.retain(|layout| layout.name != name);
        }
        "page.delete" => {
            if board.pages.len() < 2 {
                return Err("The last page stays".to_owned());
            }
            let id = board.page(&text(op, "page")?)?.id.clone();
            next.pages.retain(|page| page.id != id);
        }
        "key.put" => {
            let mut key = op["key"].clone();
            if !key.is_object() {
                return Err("The change is missing its key".to_owned());
            }
            if !whole(&key) {
                return Err("The key is not complete".to_owned());
            }
            let typed = |field: &str| key["action"][field].as_str().unwrap_or_default();
            match typed("type") {
                "keys" => drop(keys::strokes(typed("keys"), true, false)?),
                "link" => drop(web_links(typed("url"))?),
                _ => {}
            }
            if !key["id"].is_string() {
                key["id"] = new_id().into();
            }
            let tile = next.tile_mut(&text(op, "tile")?)?;
            match tile.keys.iter_mut().find(|known| known["id"] == key["id"]) {
                Some(known) => *known = key,
                None => tile.keys.push(key),
            }
        }
        "keys.customise" => customised(
            &mut next.tile_mut(&text(op, "tile")?)?.keys,
            &text(op, "set")?,
            catalog,
        ),
        "key.move" => {
            let tile = next.tile_mut(&text(op, "tile")?)?;
            let id = text(op, "key")?;
            let from = tile
                .keys
                .iter()
                .position(|key| key["id"] == id.as_str())
                .ok_or(GONE)?;
            moved(&mut tile.keys, from, number(op, "to")?);
        }
        "key.delete" => {
            let tile = next.tile_mut(&text(op, "tile")?)?;
            let id = text(op, "key")?;
            tile.keys.retain(|key| key["id"] != id.as_str());
        }
        _ => return Err("Slate cannot make that change".to_owned()),
    }
    Ok(next)
}

pub fn tried(board: &Board, op: &Value, context: &Context) -> Option<Value> {
    let next = apply(board, op, context).ok()?;
    let page = next.page(op["page"].as_str()?).ok()?;
    let columns = op["columns"].as_i64().unwrap_or(page.columns);
    Some(places(&page.fit(columns, context.catalog).tiles))
}

pub fn imported(mut board: Board, catalog: &Catalog) -> Result<Board, String> {
    let not_layout = || "That file is not a Slate layout".to_owned();
    let known = |tile: &Tile| {
        catalog.kind(&tile.kind).is_some_and(|kind| {
            tile.reading
                .as_ref()
                .is_none_or(|reading| kind.offers("reading", reading))
        })
    };
    if !board.tiles().all(known) {
        return Err(not_layout());
    }
    for (key, value) in &board.preferences {
        let shape = catalog.preferences.get(key);
        if shape.is_some_and(|shape| std::mem::discriminant(shape) != std::mem::discriminant(value))
        {
            return Err(not_layout());
        }
    }
    for page in board
        .pages
        .iter_mut()
        .chain(board.saved.iter_mut().flat_map(|layout| &mut layout.pages))
    {
        catalog.size(page);
    }
    let mut ids = HashMap::<&str, u32>::new();
    for id in board
        .pages
        .iter()
        .map(|page| &page.id)
        .chain(board.tiles().map(|tile| &tile.id))
    {
        *ids.entry(id).or_default() += 1;
    }
    if board.pages.is_empty()
        || ids.values().any(|count| *count > 1)
        || board
            .pages
            .iter()
            .any(|page| !page.tiles.iter().all(|tile| page.accepts(tile, catalog)))
    {
        return Err("Some widgets in this layout don’t fit the grid".to_owned());
    }
    Ok(board)
}
