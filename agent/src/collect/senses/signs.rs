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

pub const SENSORS: [(&str, &str); 7] = [
    ("camera", "Front camera"),
    ("mic", "Microphone"),
    ("voice", "Spoken commands"),
    ("light", "Light sensor"),
    ("motion", "Motion sensor"),
    ("magnet", "Magnet sensor"),
    ("touch", "Grip and cover sensors"),
];

pub const SIGNS: &[Sign] = &[
    moment("double clap", "Two claps", "mic"),
    moment("door knock", "A knock on the door", "mic"),
    moment("smoke alarm", "A smoke alarm", "mic"),
    moment("beeps", "An appliance beeps", "mic"),
    moment("whistle up", "A rising whistle", "mic"),
    moment("whistle down", "A falling whistle", "mic"),
    moment("spoken command", "A spoken command", "voice"),
    moment("double knock", "Two knocks on the desk", "motion"),
    moment("triple knock", "Three knocks on the desk", "motion"),
    moment("moved", "The device was moved", "motion"),
    moment("wave", "A hand waved over the device", "light"),
    moment("hover", "A hand held over the device", "light"),
    moment("lights on", "The lights went on", "light"),
    moment("lights off", "The lights went off", "light"),
    moment("swipe left", "A swipe left in the air", "camera"),
    moment("swipe right", "A swipe right in the air", "camera"),
    lasting("talking", "Somebody talks", "mic"),
    lasting("loud", "The room is loud", "mic"),
    lasting("face down", "The device lies face down", "motion"),
    lasting("flat", "The device lies flat", "motion"),
    lasting("held", "The device is in your hands", "motion"),
    lasting("dark", "The room is dark", "light"),
    lasting("second person", "A second face is there", "camera"),
    lasting("too close", "Your face is close to the screen", "camera"),
    lasting("covered", "The camera is covered", "camera"),
    lasting("magnet a", "A magnet touches it, side A", "magnet"),
    lasting("magnet b", "A magnet touches it, side B", "magnet"),
    lasting("gripped", "A hand is on the frame", "touch"),
    lasting("closed", "The cover is closed", "touch"),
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
        "here" | "gone" | "seated" => vec!["camera"],
        "light" => vec!["light"],
        "noise" => vec!["mic"],
        "sense" | "state" => names(&condition.name)
            .filter_map(sign)
            .map(|sign| sign.sensor)
            .collect(),
        _ => Vec::new(),
    }
}
