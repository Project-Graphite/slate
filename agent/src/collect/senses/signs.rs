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

pub const SENSORS: [(&str, &str); 2] = [("camera", "Front camera"), ("motion", "Motion sensor")];

pub const SIGNS: &[Sign] = &[
    moment("double knock", "Two knocks on the desk", "motion"),
    moment("triple knock", "Three knocks on the desk", "motion"),
    moment("moved", "The device was moved", "motion"),
    lasting("face down", "The device lies face down", "motion"),
    lasting("held", "The device is in your hands", "motion"),
    lasting("looking", "You look at the device", "camera"),
];

pub fn sign(name: &str) -> Option<&'static Sign> {
    SIGNS.iter().find(|sign| sign.name == name)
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

pub fn sensors(condition: &Condition) -> Vec<&'static str> {
    match condition.kind.as_str() {
        "here" | "gone" | "back" | "seated" => vec!["camera"],
        "sense" | "state" => names(&condition.name)
            .filter_map(sign)
            .map(|sign| sign.sensor)
            .collect(),
        _ => Vec::new(),
    }
}
