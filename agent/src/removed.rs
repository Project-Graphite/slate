use serde_json::Value;

const FAMILIES: [&str; 6] = ["ha", "news", "notices", "radio", "screentime", "startup"];
const PARTS: [&str; 3] = ["pad.habit.", "pad.meeting.", "pad.water."];
const TOOLS: [&str; 3] = ["apps", "listen", "water.add"];
const SHEETS: [&str; 2] = ["present", "time"];
const SLIDES: [&str; 5] = ["right", "left", "f5", "b", "esc"];
const WIDGETS: [&str; 16] = [
    "COMPUTERS",
    "DIAL",
    "HABITS",
    "HOME_ASSISTANT",
    "HOME_DASHBOARD",
    "LISTEN",
    "NEWS",
    "ON_AIR",
    "PC_NOTICES",
    "RADIO",
    "SCREEN_TIME",
    "SPECTRUM",
    "STARTUP",
    "TABLET_APPS",
    "WATER",
    "WORLD_CLOCK",
];

pub const CONDITIONS: [&str; 2] = ["home", "screentime"];
pub const FILES: [&str; 2] = ["news-read.json", "time.json"];

pub fn act(act: &str, with: &Value) -> bool {
    let word = |key: &str| with[key].as_str().unwrap_or_default();
    match act {
        "bridge.notices" | "monitor.input" | "monitor.off" | "monitor.on" => true,
        "device.dark" => word("from") == "onair",
        "routine.sheet" => SHEETS.contains(&word("sheet")),
        _ => {
            FAMILIES.contains(&act.split('.').next().unwrap_or_default())
                || PARTS.iter().any(|part| act.starts_with(part))
        }
    }
}

fn action(value: &Value) -> bool {
    match value["type"].as_str() {
        Some("tool") => value["what"]
            .as_str()
            .is_some_and(|what| TOOLS.contains(&what)),
        Some("do") => {
            let (name, with) = (value["act"].as_str().unwrap_or_default(), &value["with"]);
            let slide = name == "keys"
                && with.as_object().is_some_and(|with| with.len() == 1)
                && with["keys"]
                    .as_str()
                    .is_some_and(|keys| SLIDES.contains(&keys));
            slide || act(name, with)
        }
        _ => false,
    }
}

struct Joined {
    kind: &'static str,
    into: &'static str,
    shows: &'static str,
    size: [i64; 2],
}

const JOINED: [Joined; 2] = [
    Joined {
        kind: "NEXT_UP",
        into: "AGENDA",
        shows: "next",
        size: [4, 2],
    },
    Joined {
        kind: "MACHINE",
        into: "POWER",
        shows: "state",
        size: [3, 3],
    },
];

fn join(value: &mut Value) {
    let Some(now) = JOINED.iter().find(|one| value["kind"] == one.kind) else {
        return;
    };
    for (key, usual) in ["w", "h"].into_iter().zip(now.size) {
        if value[key].is_null() {
            value[key] = usual.into();
        }
    }
    value["kind"] = now.into.into();
    if !value["options"].is_object() {
        value["options"] = Value::Object(serde_json::Map::new());
    }
    value["options"]["shows"] = now.shows.into();
}

fn filled(value: &Value, list: &str) -> bool {
    value[list].as_array().is_some_and(|list| !list.is_empty())
}

pub fn stays(value: &mut Value) -> bool {
    join(value);
    if value["kind"]
        .as_str()
        .is_some_and(|kind| WIDGETS.contains(&kind))
        || action(value)
    {
        return false;
    }
    let had = ["stack", "steps"].map(|list| filled(value, list));
    let mut whole = true;
    match value {
        Value::Array(list) => list.retain_mut(stays),
        Value::Object(map) => map.retain(|name, inside| {
            let kept = stays(inside);
            whole &= kept || name == "held";
            kept
        }),
        _ => {}
    }
    whole && had == ["stack", "steps"].map(|list| filled(value, list))
}

pub fn from_pages(value: &mut Value) {
    let Value::Array(pages) = value else {
        return;
    };
    let (mut kept, mut emptied) = (Vec::new(), Vec::new());
    for mut page in std::mem::take(pages) {
        let had = filled(&page, "tiles");
        stays(&mut page);
        if had && !filled(&page, "tiles") {
            emptied.push(page);
        } else {
            kept.push(page);
        }
    }
    emptied.truncate(usize::from(kept.is_empty()));
    kept.extend(emptied);
    *pages = kept;
}
