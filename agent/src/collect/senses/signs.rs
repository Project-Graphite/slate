use crate::collect::routines::Condition;

pub struct Sign {
    pub name: &'static str,
    pub title: &'static str,
    pub sensor: &'static str,
    pub lasting: bool,
}

const fn moment(name: &'static str, title: &'static str, sensor: &'static str) -> Sign {
    Sign {
        name,
        title,
        sensor,
        lasting: false,
    }
}

const fn lasting(name: &'static str, title: &'static str, sensor: &'static str) -> Sign {
    Sign {
        lasting: true,
        ..moment(name, title, sensor)
    }
}

pub const CAMERA: &str = "camera";
pub const SIGHT: &str = "sight";
pub const LOOKING_AT: &str = "looking";
pub const SENSORS: [(&str, &str); 3] = [
    (CAMERA, "Front camera"),
    ("motion", "Motion sensor"),
    (SIGHT, "What the camera recognises"),
];
const SEES: &str = "sees …";

pub const SIGNS: &[Sign] = &[
    moment("double knock", "Two knocks on the desk", "motion"),
    moment("triple knock", "Three knocks on the desk", "motion"),
    moment("moved", "The device was moved", "motion"),
    lasting("face down", "The device lies face down", "motion"),
    lasting("held", "The device is in your hands", "motion"),
    lasting(LOOKING_AT, "You look at the device", CAMERA),
    lasting(SEES, "The camera sees something", SIGHT),
];

fn seen(name: &str) -> Option<&str> {
    name.strip_prefix("sees ").filter(|what| !what.is_empty())
}

pub fn sign(name: &str) -> Option<&'static Sign> {
    let name = seen(name).map_or(name, |_| SEES);
    SIGNS.iter().find(|sign| sign.name == name)
}

pub fn title(name: &str) -> Option<String> {
    seen(name)
        .map(|what| format!("The camera sees: {what}"))
        .or_else(|| Some(sign(name)?.title.to_owned()))
}

pub fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split('|').map(str::trim)
}

pub fn unknown(condition: &Condition) -> Option<String> {
    let lasting = match condition.kind.as_str() {
        "sense" => false,
        "state" => true,
        _ => return None,
    };
    let fits = |known: &&Sign| known.lasting == lasting;
    let name = names(&condition.name).find(|name| sign(name).filter(fits).is_none())?;
    let known = SIGNS.iter().filter(fits).map(|sign| sign.name);
    Some(format!(
        "“{name}” is not known here. Use one of: {}",
        known.collect::<Vec<_>>().join(", ")
    ))
}

pub fn here(condition: &Condition) -> bool {
    ["here", "gone", "back", "seated"].contains(&condition.kind.as_str())
}

pub fn awaited(conditions: &[&Condition], wanted: &str) -> bool {
    conditions
        .iter()
        .filter(|condition| ["sense", "state"].contains(&condition.kind.as_str()))
        .flat_map(|condition| names(&condition.name))
        .filter_map(sign)
        .any(|sign| sign.name == wanted)
}

pub fn sensors(condition: &Condition) -> Vec<&'static str> {
    match condition.kind.as_str() {
        _ if here(condition) => vec![CAMERA],
        "sense" | "state" => names(&condition.name)
            .filter_map(sign)
            .map(|sign| sign.sensor)
            .collect(),
        _ => Vec::new(),
    }
}
