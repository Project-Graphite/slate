use super::backup;
use super::catalog::Catalog;
use super::edit::{self, Context, STACK_LIMIT};
use super::model::{Board, Page, Tile};
use serde_json::{Value, json};
use std::collections::HashSet;

const AREAS: [(f64, f64); 11] = [
    (292.0, 552.0),
    (364.0, 762.0),
    (822.0, 304.0),
    (334.0, 316.0),
    (572.0, 600.0),
    (854.0, 1016.0),
    (932.0, 512.0),
    (1305.0, 712.0),
    (772.0, 1245.0),
    (2400.0, 1000.0),
    (700.0, 700.0),
];

fn sent() -> Value {
    serde_json::from_str(include_str!("catalogue.test.json")).unwrap()
}

fn catalog() -> Catalog {
    serde_json::from_value(sent()).unwrap()
}

fn has() -> HashSet<String> {
    [
        "sonar", "discord", "docker", "lattice", "beacon", "obs", "hermes", "nvidia", "spotify",
    ]
    .map(str::to_owned)
    .into()
}

fn tried(catalog: &Catalog, board: &Board, op: Value) -> Result<Board, String> {
    let has = has();
    let context = Context {
        catalog,
        has: &has,
        phone: false,
    };
    edit::apply(board, &op, &context)
}

fn after(board: &Board, op: Value) -> Board {
    tried(&catalog(), board, op).unwrap()
}

fn refused(board: &Board, op: Value) -> bool {
    tried(&catalog(), board, op).is_err()
}

fn sized(mut board: Board) -> Board {
    let catalog = catalog();
    board.pages.iter_mut().for_each(|page| catalog.size(page));
    board
}

fn board(value: Value) -> Board {
    sized(serde_json::from_value(value).unwrap())
}

fn home() -> Board {
    board(json!({"pages": [{"id": "a", "name": "Home", "tiles": [
        {"id": "c", "kind": "CLOCK", "x": 0, "y": 0},
        {"id": "m", "kind": "MEDIA", "x": 4, "y": 0},
    ]}]}))
}

fn tile<'a>(board: &'a Board, id: &str) -> &'a Tile {
    board.tiles().find(|tile| tile.id == id).unwrap()
}

fn defaults(phone: bool) -> Vec<Page> {
    let catalog = catalog();
    let has = has();
    edit::default_pages(
        &Context {
            catalog: &catalog,
            has: &has,
            phone,
        },
        None,
    )
}

#[test]
fn an_edit_follows_the_editors_rules() {
    let board = home();
    let moved = after(
        &board,
        json!({"op": "move", "page": "a", "tile": "c", "x": 0, "y": 4}),
    );
    assert_eq!(tile(&moved, "c").y, 4);
    for op in [
        json!({"op": "move", "page": "a", "tile": "c", "x": 11, "y": 0}),
        json!({"op": "resize", "page": "a", "tile": "c", "w": 5, "h": 3}),
        json!({"op": "page.delete", "page": "a"}),
        json!({"op": "option", "tile": "c", "key": "seconds", "value": "maybe"}),
        json!({"op": "setting", "key": "nothing", "value": "true"}),
        json!({"op": "from.the.future"}),
    ] {
        assert!(refused(&board, op.clone()), "{op}");
    }
}

#[test]
fn choices_and_keys_are_kept() {
    let board = home();
    let seconds = after(
        &board,
        json!({"op": "option", "tile": "c", "key": "seconds", "value": "yes"}),
    );
    assert_eq!(tile(&seconds, "c").options["seconds"], "yes");
    let graphite = after(
        &board,
        json!({"op": "setting", "key": "black", "value": "false"}),
    );
    assert_eq!(graphite.preferences["black"], false);

    let mut locked = board.clone();
    locked.preferences.insert("kiosk".into(), true.into());
    locked.preferences.insert("locked".into(), true.into());
    let open = after(
        &locked,
        json!({"op": "setting", "key": "kiosk", "value": "false"}),
    );
    assert_eq!(open.preferences["kiosk"], false);
    assert!(refused(
        &locked,
        json!({"op": "page.add", "after": "a", "name": "No"})
    ));

    let keys = after(&board, json!({"op": "add", "page": "a", "kind": "KEYS"}));
    let id = keys
        .tiles()
        .find(|tile| tile.kind == "KEYS")
        .unwrap()
        .id
        .clone();
    let added = after(
        &keys,
        json!({"op": "key.put", "tile": id, "key": {"label": "Mic", "action": {"type": "keys", "keys": "f9"}}}),
    );
    assert_eq!(tile(&added, &id).keys.len(), 1);
    assert_eq!(tile(&added, &id).keys[0]["label"], "Mic");
    assert!(refused(
        &keys,
        json!({"op": "key.put", "tile": id, "key": {"label": "Half", "action": {"type": "keys"}}}),
    ));
}

#[test]
fn a_key_that_can_never_work_is_not_saved() {
    let board = board(json!({"pages": [{"id": "a", "name": "Home", "tiles": [
        {"id": "k", "kind": "KEYS", "x": 0, "y": 0},
    ]}]}));
    let put = |action: Value| json!({"op": "key.put", "tile": "k", "key": {"label": "New", "action": action}});
    for action in [
        json!({"type": "keys", "keys": "ctrl+nope"}),
        json!({"type": "keys", "keys": ""}),
        json!({"type": "link", "url": "not a link"}),
    ] {
        assert!(refused(&board, put(action.clone())), "{action}");
    }
    let link = json!({"type": "link", "url": "example.com/page"});
    let saved = after(&board, put(link.clone()));
    assert_eq!(tile(&saved, "k").keys[0]["action"], link);
}

#[test]
fn a_one_tap_look_is_one_change() {
    let next = after(
        &home(),
        json!({"op": "settings", "values": {"black": "false", "kiosk": "true"}}),
    );
    assert_eq!(next.preferences.get("black"), Some(&json!(false)));
    assert_eq!(next.preferences.get("kiosk"), Some(&json!(true)));
    assert!(refused(
        &home(),
        json!({"op": "settings", "values": {"black": "false", "nothing": "1"}})
    ));
}

#[test]
fn a_locked_layout_refuses_changes_but_not_settings() {
    let mut locked = home();
    locked.preferences.insert("locked".into(), true.into());
    assert!(refused(
        &locked,
        json!({"op": "delete", "page": "a", "tile": "c"})
    ));
    let open = after(
        &locked,
        json!({"op": "setting", "key": "locked", "value": "false"}),
    );
    assert_eq!(open.preferences["locked"], false);
    let copied = after(
        &after(
            &home(),
            json!({"op": "page.add", "after": "a", "name": "Two"}),
        ),
        json!({"op": "page.duplicate", "page": "a"}),
    );
    let two = copied.pages[2].id.clone();
    let pasted = after(
        &copied,
        json!({"op": "tile.copy", "tile": "c", "page": two}),
    );
    assert_eq!(pasted.pages[2].tiles.len(), 1);
}

#[test]
fn a_widget_of_a_mod_is_added_as_that_widget() {
    let empty = board(json!({"pages": [{"id": "a", "name": "Home", "tiles": []}]}));
    let added = after(
        &empty,
        json!({"op": "add", "page": "a", "kind": "MOD", "widget": "lamps/room", "w": 3, "h": 2}),
    );
    let lamps = added.tiles().next().unwrap();
    assert_eq!(lamps.options["widget"], "lamps/room");
    assert_eq!((lamps.w, lamps.h), (3, 2));
}

#[test]
fn a_widget_without_room_opens_on_a_page_of_its_own() {
    let full = board(json!({"pages": [{"id": "a", "name": "Home", "tiles": [
        {"id": "c", "kind": "CLOCK", "name": "Cairo", "x": 0, "y": 0, "w": 12, "h": 8},
    ]}]}));
    for (op, name) in [
        (json!({"op": "add", "page": "a", "kind": "CLOCK"}), "Clock"),
        (
            json!({"op": "tile.copy", "page": "a", "tile": "c"}),
            "Cairo",
        ),
    ] {
        let next = after(&full, op);
        assert_eq!(next.pages[0], full.pages[0]);
        assert_eq!(next.pages[1].name, name);
        assert_eq!(next.pages[1].tiles.len(), 1);
    }
}

#[test]
fn a_ready_set_of_keys_can_be_started_from_the_window() {
    let board = board(json!({"pages": [{"id": "a", "name": "Home", "tiles": [
        {"id": "k", "kind": "APP_KEYS", "x": 0, "y": 0},
    ]}]}));
    let own = after(
        &board,
        json!({"op": "keys.customise", "tile": "k", "set": "excel"}),
    );
    assert!(!tile(&own, "k").keys.is_empty());
    assert!(tile(&own, "k").keys.iter().all(|key| key["set"] == "excel"));
}

#[test]
fn a_duplicated_page_shares_no_ids() {
    let board = after(&home(), json!({"op": "page.duplicate", "page": "a"}));
    assert_eq!(board.pages[1].name, "Home copy");
    let ids: HashSet<&str> = board
        .pages
        .iter()
        .map(|page| page.id.as_str())
        .chain(board.tiles().map(|tile| tile.id.as_str()))
        .collect();
    assert_eq!(ids.len(), 6);
}

#[test]
fn the_stack_holds_only_widgets_it_knows() {
    let board = board(json!({"pages": [{"id": "a", "name": "Home", "tiles": [
        {"id": "s", "kind": "STACK", "x": 0, "y": 0},
    ]}]}));
    let stacked =
        |names: &[&str]| json!({"op": "option", "tile": "s", "key": "stack", "value": names});
    let filled = after(&board, stacked(&["CLOCK", "MEDIA"]));
    let children = &tile(&filled, "s").stack;
    assert_eq!(
        children.iter().map(|child| &child.kind).collect::<Vec<_>>(),
        ["CLOCK", "MEDIA"]
    );
    let media = children[1].id.clone();
    let renamed = after(
        &filled,
        json!({"op": "option", "tile": media, "key": "name", "value": "Mine"}),
    );
    assert_eq!(tile(&renamed, &media).name, "Mine");
    let fewer = after(&filled, stacked(&["MEDIA"]));
    assert_eq!(tile(&fewer, "s").stack.len(), 1);
    assert_eq!(tile(&fewer, "s").stack[0].id, media);
    assert!(refused(&board, stacked(&["STACK"])));
    assert!(refused(&board, stacked(&["CLOCK"; STACK_LIMIT + 1])));
}

#[test]
fn every_page_fits_every_window() {
    let catalog = catalog();
    let pages: Vec<Page> = defaults(false).into_iter().chain(defaults(true)).collect();
    for (width, height) in AREAS {
        for page in &pages {
            let at = format!(
                "{} {}x{} in {width}x{height}",
                page.name, page.columns, page.rows
            );
            let arrangement = page.arrange(page.columns_for(width, height), &catalog);
            let shown: HashSet<&str> = arrangement.tiles.iter().map(|tile| &*tile.id).collect();
            assert_eq!(
                shown,
                page.tiles.iter().map(|tile| &*tile.id).collect(),
                "{at}"
            );
            let mut cells = HashSet::new();
            for tile in &arrangement.tiles {
                let least = catalog.least(&tile.kind);
                assert!(
                    tile.w >= least.0.min(arrangement.columns) && tile.h >= least.1,
                    "{at} is too small"
                );
                for x in tile.x..tile.x + tile.w {
                    for y in tile.y..tile.y + tile.h {
                        assert!(cells.insert((x, y)), "{at} overlaps");
                        assert!(
                            x >= 0 && x < arrangement.columns && y >= 0 && y < arrangement.rows,
                            "{at} is outside"
                        );
                    }
                }
            }
            assert!(
                width / arrangement.columns as f64 >= 52.0,
                "{at} has narrow cells"
            );
            assert!(
                page.row_height(&arrangement, height, 10.0) >= 48.0,
                "{at} has low cells"
            );
        }
    }
}

#[test]
fn screens_of_each_size_open_as_they_did() {
    let catalog = catalog();
    for page in defaults(false) {
        assert_eq!(page.columns_for(1305.0, 712.0), 12);
        assert_eq!(page.columns_for(772.0, 1245.0), 6);
        assert_eq!(
            page.row_height(&page.arrange(12, &catalog), 712.0, 10.0),
            90.25
        );
        let half = page.arrange(6, &catalog);
        assert_eq!(half.tiles.len(), page.tiles.len());
        let cells: i64 = half.tiles.iter().map(|tile| tile.w * tile.h).sum();
        assert_eq!(cells, half.columns * half.rows, "{} has gaps", page.name);
    }
    for page in defaults(true) {
        assert_eq!(page.columns_for(332.0, 700.0), 4);
        assert_eq!(page.columns_for(1305.0, 712.0), 8);
    }
}

#[test]
fn every_default_tile_fits_its_page() {
    let catalog = catalog();
    for page in defaults(false) {
        for tile in &page.tiles {
            assert!(page.accepts(tile, &catalog), "{}: {}", page.name, tile.kind);
        }
    }
}

#[test]
fn editing_another_size_leaves_the_saved_page_alone() {
    let catalog = catalog();
    let page = defaults(false).remove(0);
    let narrow = page.fit(4, &catalog);
    let first = narrow.tiles[0].clone();
    let low = catalog.least(&first.kind).1;
    let mut grown = narrow.with(Tile {
        y: narrow.rows,
        h: low,
        ..first.clone()
    });
    grown.rows = narrow.rows + low;
    let edited = page.keep(grown);
    assert_eq!(edited.tiles, page.tiles);
    let found = edited.fit(4, &catalog);
    assert_eq!(
        found
            .tiles
            .iter()
            .find(|tile| tile.id == first.id)
            .unwrap()
            .y,
        narrow.rows
    );
    assert_eq!(
        edited.duplicate("copy".to_owned()).fitted["4"].len(),
        page.tiles.len()
    );
}

#[test]
fn the_window_resizes_a_widget_on_another_size() {
    let catalog = catalog();
    let mut page = defaults(false).remove(0);
    page.tiles.truncate(2);
    let board = Board {
        pages: vec![page.clone()],
        ..Board::default()
    };
    let first = page.fit(4, &catalog).tiles.remove(0);
    let edited = after(
        &board,
        json!({"op": "resize", "page": page.id, "tile": first.id, "columns": 4, "w": 2, "h": first.h}),
    );
    assert_eq!(edited.pages[0].tiles, page.tiles);
    let spot = edited.pages[0].fitted["4"]
        .iter()
        .find(|spot| spot.id == first.id)
        .unwrap();
    assert_eq!(spot.w, 2);
}

#[test]
fn a_tile_moves_only_where_it_fits() {
    let catalog = catalog();
    let page = board(json!({"pages": [{"id": "p", "name": "P", "tiles": [
        {"id": "left", "kind": "CLOCK", "x": 0, "y": 0},
        {"id": "right", "kind": "WEATHER", "x": 4, "y": 0},
    ]}]}))
    .pages
    .remove(0);
    let left = &page.tiles[0];
    let swapped = page.moved(left, 4, 0, &catalog).unwrap();
    let x = |id: &str| swapped.tiles.iter().find(|tile| tile.id == id).unwrap().x;
    assert_eq!((x("left"), x("right")), (4, 0));
    for (x, y) in [(-1, 0), (10, 0), (2, 0)] {
        assert!(page.moved(left, x, y, &catalog).is_none(), "{x},{y}");
    }
    assert_eq!(page.room_for("CLOCK", &catalog).unwrap().x, 8);
    let full = board(json!({"pages": [{"id": "f", "name": "Full", "tiles": [
        {"kind": "KEYS", "x": 0, "y": 0, "w": 9, "h": 8},
    ]}]}))
    .pages
    .remove(0);
    assert_eq!(full.room_for("PROCESSES", &catalog).unwrap().w, 3);
    assert!(full.room_for("SONAR", &catalog).is_none());
}

#[test]
fn a_dropped_widget_gets_its_place_and_the_others_make_room() {
    let catalog = catalog();
    let page = |tiles: Value| {
        board(json!({"pages": [{"id": "p", "name": "P", "tiles": tiles}]}))
            .pages
            .remove(0)
    };
    let dropped = |page: &Page, (x, y, w, h): (i64, i64, i64, i64)| {
        let wanted = Tile {
            x,
            y,
            w,
            h,
            ..page.tiles[0].clone()
        };
        let next = page.making_room(&wanted, &catalog)?;
        Some(["a", "b"].map(|id| {
            let tile = next.tiles.iter().find(|tile| tile.id == id).unwrap();
            (tile.x, tile.y, tile.w, tile.h)
        }))
    };
    let free = page(json!([
        {"id": "a", "kind": "CLOCK", "x": 0, "y": 0, "w": 4, "h": 3},
        {"id": "b", "kind": "MEDIA", "x": 4, "y": 0, "w": 5, "h": 4},
    ]));
    for (wanted, given) in [
        ((5, 0, 4, 3), Some([(5, 0, 4, 3), (4, 3, 5, 4)])),
        ((0, 0, 5, 3), Some([(0, 0, 5, 3), (5, 0, 4, 4)])),
        ((0, 0, 7, 3), Some([(0, 0, 7, 3), (7, 0, 5, 4)])),
        ((0, 0, 12, 8), None),
        ((11, 0, 4, 3), None),
    ] {
        assert_eq!(dropped(&free, wanted), given, "{wanted:?}");
    }
    let full = page(json!([
        {"id": "a", "kind": "CLOCK", "x": 8, "y": 0, "w": 4, "h": 8},
        {"id": "b", "kind": "WEATHER", "x": 0, "y": 0, "w": 8, "h": 8},
    ]));
    assert_eq!(
        dropped(&full, (2, 0, 4, 8)),
        Some([(0, 0, 8, 8), (8, 0, 4, 8)])
    );
}

#[test]
fn making_room_never_loses_or_covers_a_widget() {
    let catalog = catalog();
    for page in defaults(false) {
        for tile in &page.tiles {
            for (x, y) in (0..page.rows).flat_map(|y| (0..page.columns).map(move |x| (x, y))) {
                let moved = Tile {
                    x,
                    y,
                    ..tile.clone()
                };
                let sized = Tile {
                    w: x + 1,
                    h: y + 1,
                    ..tile.clone()
                };
                for next in [moved, sized]
                    .iter()
                    .filter_map(|wanted| page.making_room(wanted, &catalog))
                {
                    assert_eq!(next.tiles.len(), page.tiles.len());
                    assert!(next.tiles.iter().all(|tile| next.accepts(tile, &catalog)));
                }
            }
        }
    }
}

#[test]
fn every_operation_of_the_window_is_understood() {
    let mut board = home();
    let mut run = |op: Value| {
        board = after(&board, op.clone());
        board.clone()
    };
    run(json!({"op": "page.add", "after": "a", "name": "Second"}));
    let second = run(json!({"op": "page.rename", "page": "a", "name": "First"})).pages[1]
        .id
        .clone();
    run(json!({"op": "page.icon", "page": second, "icon": "music"}));
    run(json!({"op": "page.look", "page": second, "key": "wallpaper", "value": "abc"}));
    run(json!({"op": "page.grid", "page": second, "columns": 14, "rows": 9}));
    run(json!({"op": "page.home", "page": second}));
    run(json!({"op": "wallpaper", "value": "def"}));
    run(json!({"op": "aodOwn", "value": "ghi"}));
    run(json!({"op": "tile.copy", "tile": "c", "page": second}));
    run(json!({"op": "page.template", "template": "planner", "after": second}));
    run(json!({"op": "layout.save", "name": "Work"}));
    run(json!({"op": "page.move", "page": second, "to": 0}));
    let saved = run(json!({"op": "delete", "page": "a", "tile": "m"}));
    assert_eq!(saved.pages[0].id, second);
    assert_eq!((saved.pages[0].columns, saved.pages[0].rows), (14, 9));
    assert_eq!(saved.pages.len(), 3);
    assert_eq!(saved.pages[1].tiles.len(), 1);
    assert_eq!(
        saved.files().into_iter().collect::<Vec<_>>(),
        ["abc", "def", "ghi"]
    );
    let back = run(json!({"op": "layout.use", "name": "Work"}));
    assert_eq!(back.pages[0].id, "a");
    run(json!({"op": "layout.delete", "name": "Work"}));
    run(json!({"op": "page.delete", "page": second}));
    run(json!({"op": "page.arrange", "page": "a"}));
    let reset = run(json!({"op": "reset"}));
    assert_eq!(reset.pages.len(), defaults(false).len());
    assert!(reset.saved.is_empty());
}

#[test]
fn a_page_that_drops_from_the_top_is_never_the_home_page() {
    let board = after(
        &home(),
        json!({"op": "page.add", "after": "a", "name": "Second"}),
    );
    let second = board.pages[1].id.clone();
    let dropped = after(
        &board,
        json!({"op": "page.drop", "page": second, "on": true}),
    );
    assert_eq!(dropped.preference("dropPage"), second);
    assert!(refused(
        &dropped,
        json!({"op": "page.drop", "page": "a", "on": true})
    ));
    let first = after(
        &dropped,
        json!({"op": "page.move", "page": second, "to": 0}),
    );
    assert_eq!(first.pages[first.home()].id, "a");
    let back = after(
        &dropped,
        json!({"op": "page.drop", "page": second, "on": false}),
    );
    assert_eq!(back.preference("dropPage"), "");
}

#[test]
fn keys_are_customised_moved_and_deleted() {
    let board = board(json!({"pages": [{"id": "a", "name": "Home", "tiles": [
        {"id": "k", "kind": "APP_KEYS", "x": 0, "y": 0},
    ]}]}));
    let own = after(
        &board,
        json!({"op": "keys.customise", "tile": "k", "set": ""}),
    );
    let ids: Vec<String> = tile(&own, "k")
        .keys
        .iter()
        .map(|key| key["id"].as_str().unwrap().to_owned())
        .collect();
    assert!(ids.len() > 2);
    let moved = after(
        &own,
        json!({"op": "key.move", "tile": "k", "key": ids[0], "to": 1}),
    );
    assert_eq!(tile(&moved, "k").keys[1]["id"], ids[0].as_str());
    let fewer = after(
        &moved,
        json!({"op": "key.delete", "tile": "k", "key": ids[0]}),
    );
    assert_eq!(tile(&fewer, "k").keys.len(), ids.len() - 1);
}

#[test]
fn unknown_fields_survive_a_round_trip_and_an_edit() {
    let written = json!({
        "later": {"a": 1},
        "preferences": {"newSetting": "x"},
        "pages": [{"id": "a", "name": "Home", "shape": "round", "tiles": [
            {"id": "c", "kind": "CLOCK", "x": 0, "y": 0, "w": 4, "h": 3, "glow": true,
             "keys": [{"id": "k", "label": "L", "action": {"type": "new-kind", "more": 2}}]},
        ]}],
        "saved": [{"name": "S", "pages": [], "when": 5}],
    });
    let board: Board = serde_json::from_value(written.clone()).unwrap();
    assert_eq!(serde_json::to_value(&board).unwrap(), written);
    let edited = after(
        &board,
        json!({"op": "page.rename", "page": "a", "name": "New"}),
    );
    let kept = serde_json::to_value(&edited).unwrap();
    assert_eq!(kept["later"], written["later"]);
    assert_eq!(kept["pages"][0]["shape"], "round");
    assert_eq!(kept["pages"][0]["tiles"], written["pages"][0]["tiles"]);
    assert_eq!(kept["saved"], written["saved"]);
}

#[test]
fn a_board_with_a_removed_widget_or_key_loads_without_them() {
    let apps = json!({"type": "tool", "what": "apps"});
    let focus = json!({"type": "tool", "what": "focus"});
    let pages = json!([{"id": "p", "name": "Home", "tiles": [
        {"id": "a", "kind": "TABLET_APPS", "x": 0, "y": 0},
        {"id": "s", "kind": "STACK", "x": 5, "y": 0, "stack": [
            {"id": "b", "kind": "TABLET_APPS", "x": 0, "y": 0},
            {"id": "c", "kind": "CLOCK", "x": 0, "y": 0},
        ]},
        {"id": "k", "kind": "KEYS", "x": 0, "y": 4, "keys": [
            {"label": "Apps", "action": apps},
            {"label": "Both", "action": {"type": "toggle", "on": apps, "off": focus}},
            {"label": "Steps", "action": {"type": "steps", "steps": [{"action": apps}, {"action": focus}]}},
            {"label": "Focus", "action": focus, "held": apps},
        ]},
    ]}]);
    let old = json!({"slate": 1, "board": {"pages": pages, "saved": [{"name": "Old", "pages": pages}]}, "files": {}});
    let back = backup::restored(&old.to_string(), &home(), &catalog())
        .unwrap()
        .board;
    for page in [&back.pages[0], &back.saved[0].pages[0]] {
        let kinds: Vec<&str> = page
            .tiles
            .iter()
            .flat_map(Tile::with_stacked)
            .map(|tile| tile.kind.as_str())
            .collect();
        assert_eq!(kinds, ["STACK", "CLOCK", "KEYS"]);
        assert_eq!(
            page.tiles[1].keys,
            [
                json!({"label": "Steps", "action": {"type": "steps", "steps": [{"action": focus}]}}),
                json!({"label": "Focus", "action": focus}),
            ]
        );
    }
}

#[test]
fn a_board_from_before_a_part_was_removed_opens_without_its_widgets_and_keys() {
    let run = |act: &str, with: Value| json!({"type": "do", "act": act, "with": with});
    let lock = run("pc.lock", json!({}));
    let key = |name: &str, action: Value| json!({"label": name, "action": action});
    let gone = [
        "DIAL",
        "WORLD_CLOCK",
        "COMPUTERS",
        "PC_NOTICES",
        "STARTUP",
        "SCREEN_TIME",
        "RADIO",
        "LISTEN",
        "ON_AIR",
        "HABITS",
        "WATER",
        "NEWS",
        "HOME_ASSISTANT",
        "HOME_DASHBOARD",
        "SPECTRUM",
    ];
    let mut tiles = gone
        .iter()
        .enumerate()
        .map(|(at, kind)| json!({"id": kind, "kind": kind, "x": at, "y": 0, "zones": ["Asia/Tokyo"]}))
        .collect::<Vec<_>>();
    let only_gone = json!({"id": "g", "name": "Gone", "tiles": tiles});
    tiles.extend([
        json!({"id": "t", "kind": "TIMER", "x": 0, "y": 4, "options": {"shows": "meeting"}}),
        json!({"id": "s", "kind": "STACK", "x": 4, "y": 4, "stack": [{"id": "r", "kind": "RADIO", "x": 0, "y": 0}]}),
        json!({"id": "k", "kind": "KEYS", "x": 6, "y": 4, "keys": [
            key("Next slide", run("keys", json!({"keys": "right"}))),
            key("Light", run("ha.toggle", json!({"id": "light.desk"}))),
            key("PC notifications", run("bridge.notices", json!({}))),
            key("Water", json!({"type": "tool", "what": "water.add"})),
            key("Listen", json!({"type": "tool", "what": "listen"})),
            key("On air", run("device.dark", json!({"from": "onair"}))),
            key("Remote", run("routine.sheet", json!({"sheet": "present"}))),
            key("Only radio", json!({"type": "steps", "steps": [{"action": run("radio.stop", json!({}))}]})),
            key("Night", run("device.dark", json!({}))),
            key("Copy", run("keys", json!({"keys": "ctrl+c"}))),
            key("Lock", lock),
        ]}),
    ]);
    let old = json!({"slate": 1, "files": {}, "board": {
        "pages": [only_gone, {"id": "p", "name": "Home", "tiles": tiles}],
        "preferences": {"turnEvery": 30, "turnPause": 60, "noticeAlert": "banner",
            "chargeCare": true, "chargeLow": 30, "chargeHigh": 80, "vibrate": false},
    }});
    let back = backup::restored(&old.to_string(), &home(), &catalog())
        .unwrap()
        .board;
    assert_eq!(back.pages.len(), 1);
    assert_eq!(back.preferences["vibrate"], false);
    let kinds: Vec<&str> = back.tiles().map(|tile| tile.kind.as_str()).collect();
    assert_eq!(kinds, ["TIMER", "KEYS"]);
    let keys: Vec<&str> = tile(&back, "k")
        .keys
        .iter()
        .map(|key| key["label"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["Night", "Copy", "Lock"]);
}

#[test]
fn the_sound_bars_leave_as_a_widget_and_the_rest_of_the_page_stays() {
    let old = json!({"slate": 1, "files": {}, "board": {"pages": [{"id": "p", "name": "Home", "tiles": [
        {"id": "s", "kind": "SPECTRUM", "x": 0, "y": 0},
        {"id": "c", "kind": "CLOCK", "x": 6, "y": 0},
        {"id": "k", "kind": "STACK", "x": 0, "y": 4, "stack": [
            {"id": "i", "kind": "SPECTRUM", "x": 0, "y": 0}, {"id": "n", "kind": "NOTE", "x": 0, "y": 0}]},
    ]}]}});
    let back = backup::restored(&old.to_string(), &home(), &catalog())
        .unwrap()
        .board;
    let kinds: Vec<&str> = back.tiles().map(|tile| tile.kind.as_str()).collect();
    assert!(!kinds.contains(&"SPECTRUM"));
    assert_eq!(kinds[0], "CLOCK");
    assert_eq!(tile(&back, "k").stack.len(), 1);
}

#[test]
fn a_board_of_removed_widgets_alone_keeps_one_empty_page() {
    let page = |id: &str| json!({"id": id, "name": id, "tiles": [{"id": id, "kind": "NEWS", "x": 0, "y": 0}]});
    let old = json!({"slate": 1, "board": {"pages": [page("a"), page("b")]}, "files": {}});
    let back = backup::restored(&old.to_string(), &home(), &catalog())
        .unwrap()
        .board;
    assert_eq!(back.pages.len(), 1);
    assert!(back.pages[0].tiles.is_empty());
}

#[test]
fn a_layout_comes_back_only_when_it_fits() {
    let catalog = catalog();
    let mut current = home();
    current.preferences.insert("kiosk".into(), true.into());
    let mut wanted = current.clone();
    wanted.pages[0].icon = "pic:abc".to_owned();
    let text = backup::text(&wanted, |id| (id == "abc").then(|| vec![1, 2, 3, 4]));
    let back = backup::restored(&text, &current, &catalog).unwrap();
    assert_eq!(back.board, wanted);
    assert_eq!(back.files["abc"], [1, 2, 3, 4]);

    let bare = serde_json::to_string(&home()).unwrap();
    assert_eq!(
        backup::restored(&bare, &current, &catalog).unwrap().board,
        current
    );
    let mut overlapping = home();
    overlapping.pages[0].tiles[1].x = 0;
    for broken in [
        "nonsense".to_owned(),
        serde_json::to_string(&overlapping).unwrap(),
        r#"{"pages":[{"name":"P","tiles":[{"kind":"NOTHING","x":0,"y":0}]}]}"#.to_owned(),
        r#"{"slate":1,"board":{"pages":[{"name":"P"}]},"files":{"abc":"!!"}}"#.to_owned(),
    ] {
        assert!(
            backup::restored(&broken, &current, &catalog).is_err(),
            "{broken}"
        );
    }
}

#[test]
fn a_backup_in_the_old_format_still_loads() {
    let old = r#"{"slate":1,"board":{"pages":[{"name":"Home","tiles":[
        {"kind":"STAT","x":0,"y":0,"reading":"DOWN"},
        {"kind":"KEYS","x":4,"y":0,"keys":[{"label":"Record","action":{"type":"keys","keys":"ctrl+/"}}]}
    ]}],"tools":{"notes":[]}},"files":{}}"#;
    let back = backup::restored(old, &home(), &catalog()).unwrap().board;
    assert!(!back.rest.contains_key("tools"));
    let keys = &back.pages[0].tiles[1].keys;
    assert_eq!(keys[0]["action"], json!({"type": "keys", "keys": "ctrl+/"}));
}

#[test]
fn a_board_with_removed_settings_still_loads() {
    let old = r#"{"slate":1,"board":{"pages":[{"name":"Home","tiles":[
        {"kind":"MEDIA","x":0,"y":0,"options":{"bars":"48","speed":"slow","peaks":"false"}}
    ]}],"preferences":{"sleepWithPc":true,"switchCountdown":5,"switchGap":10,"ruleHold":15,
        "volumeTurns":true,"wallpaperPlace":"top","wallpaperZoom":160,"toneDone":"BELL",
        "toneFailed":"BEEPS","nightInk":"GREY","nightNear":false,"aodSize":130}},"files":{}}"#;
    let back = backup::restored(old, &home(), &catalog()).unwrap().board;
    assert_eq!(back.pages[0].tiles[0].kind, "MEDIA");
}

#[test]
fn one_choice_that_sets_several_things_reads_back_as_that_choice() {
    let catalog = catalog();
    let reads = |board: &Board, key: &str| edit::read_setting(&catalog, &board.preferences, key);
    let set = |board: &Board, key: &str, value: &str| {
        after(board, json!({"op": "setting", "key": key, "value": value}))
    };
    assert_eq!(reads(&home(), "cards"), "flat");
    let airy = set(&home(), "cards", "airy");
    assert_eq!(airy.preferences.get("corners"), Some(&json!(28)));
    assert_eq!(airy.preferences.get("edges"), Some(&json!("SHADOW")));
    assert_eq!(airy.preferences.get("cards"), None);
    assert_eq!(reads(&airy, "cards"), "airy");
    let mut own = airy;
    own.preferences.insert("corners".to_owned(), 21.into());
    assert_eq!(reads(&own, "cards"), "");
    let american = set(&home(), "measures", "american");
    assert_eq!(
        american.preferences["units"],
        json!({"degrees": "FAHRENHEIT", "wind": "MPH", "rain": "INCH", "pressure": "INHG"})
    );
    assert_eq!(reads(&american, "measures"), "american");
    assert!(refused(
        &home(),
        json!({"op": "setting", "key": "cards", "value": "round"})
    ));
}

#[test]
fn the_pieces_of_a_choice_can_still_be_set_by_name() {
    let vibrates = after(
        &home(),
        json!({"op": "settings", "values": {"vibrate": "false", "toneMessage": "BELL"}}),
    );
    assert_eq!(vibrates.preferences.get("vibrate"), Some(&json!(false)));
    assert_eq!(
        edit::read_pieces(&catalog(), &vibrates.preferences)["toneMessage"],
        "BELL"
    );
    assert!(refused(
        &home(),
        json!({"op": "setting", "key": "vibrate", "value": "perhaps"})
    ));
}

#[test]
fn a_number_between_two_steps_reads_as_the_nearest_and_never_as_never() {
    let reads = |key: &str, value: i64| {
        let preferences = [(key.to_owned(), json!(value))].into_iter().collect();
        edit::read_setting(&catalog(), &preferences, key)
    };
    assert_eq!(reads("textSize", 105), "100");
    assert_eq!(reads("homeAfter", 1), "30");
    assert_eq!(reads("homeAfter", 0), "0");
    assert_eq!(reads("dockAway", 20), "5");
}

#[test]
fn a_page_changes_the_whole_choice_and_forgets_its_former_pieces() {
    let mut former = home();
    former.pages[0].look = [("corners", "28"), ("gap", "4"), ("wallpaper", "abc")]
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .into();
    let look = |value: &str| {
        let op = json!({"op": "page.look", "page": "a", "key": "cards", "value": value});
        serde_json::to_value(&after(&former, op).pages[0].look).unwrap()
    };
    assert_eq!(look("bare"), json!({"cards": "bare", "wallpaper": "abc"}));
    assert_eq!(look(""), json!({"wallpaper": "abc"}));
}

#[test]
fn a_widget_that_joined_another_keeps_its_place_and_what_it_showed() {
    let old = json!({"pages": [{"id": "p", "name": "Home", "tiles": [
        {"id": "n", "kind": "NEXT_UP", "x": 0, "y": 0, "options": {"allDay": "yes"}},
        {"id": "s", "kind": "STACK", "x": 4, "y": 0, "stack": [
            {"id": "m", "kind": "MACHINE", "x": 0, "y": 0, "w": 4, "h": 2},
        ]},
    ]}]});
    let now = board(old);
    let next = tile(&now, "n");
    assert_eq!((next.kind.as_str(), next.w, next.h), ("AGENDA", 4, 2));
    assert_eq!(
        serde_json::to_value(&next.options).unwrap(),
        json!({"allDay": "yes", "shows": "next"})
    );
    let machine = tile(&now, "m");
    assert_eq!(
        (machine.kind.as_str(), machine.w, machine.h),
        ("POWER", 4, 2)
    );
    assert_eq!(
        serde_json::to_value(&machine.options).unwrap(),
        json!({"shows": "state"})
    );
}
