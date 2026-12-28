use serde::Serialize;

#[derive(Serialize)]
pub struct Kind {
    pub id: &'static str,
    pub title: &'static str,
    pub says: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub value: Option<f64>,
    pub ops: &'static [&'static str],
    pub arg: &'static str,
    #[serde(skip)]
    pub topics: &'static [&'static str],
}

const PLAIN: Kind = Kind {
    id: "",
    title: "",
    says: "",
    name: "",
    unit: "",
    value: None,
    ops: &[],
    arg: "",
    topics: &[],
};
const LEVELS: &[&str] = &[">", "<"];

const fn level(
    id: &'static str,
    title: &'static str,
    says: &'static str,
    unit: &'static str,
    value: f64,
    topics: &'static [&'static str],
) -> Kind {
    Kind {
        id,
        title,
        says,
        unit,
        value: Some(value),
        ops: LEVELS,
        topics,
        ..PLAIN
    }
}

const fn named(
    id: &'static str,
    title: &'static str,
    says: &'static str,
    name: &'static str,
    topics: &'static [&'static str],
) -> Kind {
    Kind {
        id,
        title,
        says,
        name,
        topics,
        ..PLAIN
    }
}

pub const KINDS: &[Kind] = &[
    named(
        "app",
        "An app is active",
        "{name} is active",
        "code.exe|devenv.exe",
        &["front"],
    ),
    named(
        "running",
        "An app is running",
        "{name} is running",
        "obs64.exe",
        &[],
    ),
    named(
        "fullscreen",
        "An app is in full screen",
        "an app is in full screen",
        "",
        &["front"],
    ),
    named(
        "game",
        "A game is running",
        "{name} is being played",
        "Any game, or part of its name",
        &["games"],
    ),
    named("locked", "The PC is locked", "the PC is locked", "", &[]),
    named(
        "dark",
        "The screens are off",
        "the screens are off",
        "",
        &[],
    ),
    named(
        "asleep",
        "The PC goes to sleep",
        "the PC goes to sleep",
        "",
        &[],
    ),
    Kind {
        id: "idle",
        title: "The PC is idle",
        says: "the PC has been idle for {value} min",
        unit: "min",
        value: Some(5.0),
        ..PLAIN
    },
    named(
        "kept",
        "An app keeps the PC awake",
        "an app keeps the PC awake",
        "",
        &[],
    ),
    named(
        "unplugged",
        "The PC runs on battery",
        "the PC runs on battery",
        "",
        &[],
    ),
    Kind {
        id: "time",
        title: "Time of day",
        says: "it is {arg}",
        arg: "22:00-07:00",
        ..PLAIN
    },
    Kind {
        id: "days",
        title: "Day of the week",
        says: "it is {arg}",
        arg: "mon,tue or weekdays",
        ..PLAIN
    },
    named("sunup", "The sun is up", "the sun is up", "", &["weather"]),
    named(
        "sundown",
        "The sun is down",
        "the sun is down",
        "",
        &["weather"],
    ),
    named(
        "newday",
        "A new day starts",
        "you first use the PC that day",
        "",
        &[],
    ),
    level(
        "cpu",
        "CPU load",
        "CPU load is {op} {value} %",
        "%",
        90.0,
        &["stats"],
    ),
    level(
        "gpu",
        "GPU load",
        "GPU load is {op} {value} %",
        "%",
        90.0,
        &["stats"],
    ),
    level(
        "memory",
        "Memory in use",
        "memory is {op} {value} %",
        "%",
        90.0,
        &["stats"],
    ),
    level(
        "cputemp",
        "CPU temperature",
        "the CPU is {op} {value} °C",
        "°C",
        85.0,
        &["stats"],
    ),
    level(
        "gputemp",
        "GPU temperature",
        "the GPU is {op} {value} °C",
        "°C",
        80.0,
        &["stats"],
    ),
    Kind {
        id: "battery",
        title: "Battery level",
        says: "the battery of {name} is {op} {value} %",
        name: "Leave blank for any battery or enter part of a device name",
        unit: "%",
        value: Some(20.0),
        ops: LEVELS,
        topics: &["batteries"],
        ..PLAIN
    },
    named(
        "device",
        "A device is connected",
        "{name} is connected to the PC",
        "Any device, or part of its name",
        &[],
    ),
    named(
        "charging",
        "A device is charging",
        "{name} is charging",
        "Any device, or part of its name",
        &[],
    ),
    Kind {
        id: "devicetemp",
        title: "A device's battery is warm",
        says: "the battery of {name} is {op} {value} °C",
        name: "Any device, or part of its name",
        unit: "°C",
        value: Some(40.0),
        ops: LEVELS,
        ..PLAIN
    },
    named(
        "monitor",
        "A screen is connected",
        "the screen {name} is connected",
        "Part of the screen's name",
        &["monitors"],
    ),
    named(
        "sound",
        "An audio device is available",
        "the audio device {name} is available",
        "Part of the device's name",
        &["devices"],
    ),
    named(
        "music",
        "Music or video plays",
        "media is playing in {name}",
        "Any app, or part of its name",
        &["media"],
    ),
    named(
        "mic",
        "The microphone is in use",
        "the microphone is used by {name}",
        "Any app, or part of its name",
        &["privacy"],
    ),
    named(
        "camera",
        "The camera is in use",
        "the camera is used by {name}",
        "Any app, or part of its name",
        &["privacy"],
    ),
    named(
        "call",
        "You are in a Discord call",
        "you are in a call in {name}",
        "Any channel, or part of its name",
        &["discord"],
    ),
    named(
        "live",
        "OBS is live or recording",
        "OBS is live or recording",
        "",
        &["obs"],
    ),
    named(
        "streaming",
        "OBS is streaming",
        "OBS is streaming",
        "",
        &["obs"],
    ),
    named(
        "recording",
        "The PC is recording",
        "the PC is recording",
        "",
        &["obs", "capture"],
    ),
    named(
        "offline",
        "Internet connection lost",
        "the PC is offline",
        "",
        &[],
    ),
    Kind {
        id: "ping",
        title: "Ping is high",
        says: "ping to {name} is {op} {value} ms",
        name: "Any target, or part of its name",
        unit: "ms",
        value: Some(150.0),
        ops: LEVELS,
        topics: &["network"],
        ..PLAIN
    },
    named(
        "event",
        "A calendar event is in progress",
        "an event {name} is in progress",
        "Any event, or part of its title",
        &["calendar"],
    ),
    Kind {
        id: "soon",
        title: "A calendar event starts soon",
        says: "an event {name} starts within {value} min",
        name: "Any event, or part of its title",
        unit: "min",
        value: Some(10.0),
        topics: &["calendar"],
        ..PLAIN
    },
    named(
        "sense",
        "A sensor is triggered",
        "a device senses {name}",
        "double knock|triple knock",
        &["senses"],
    ),
    named(
        "state",
        "Device sensor state",
        "a device senses {name}",
        "looking|face down|held|sees person",
        &["senses"],
    ),
    named(
        "here",
        "You are at the desk",
        "you are at the desk",
        "",
        &["senses"],
    ),
    Kind {
        id: "gone",
        title: "You are away from the desk",
        says: "you have been away for {value} min",
        unit: "min",
        value: Some(5.0),
        topics: &["senses"],
        ..PLAIN
    },
    Kind {
        id: "back",
        title: "You come back to the desk",
        says: "you come back after {value} min away",
        unit: "min",
        value: Some(10.0),
        topics: &["senses"],
        ..PLAIN
    },
    Kind {
        id: "seated",
        title: "You stay seated",
        says: "you have been sitting for {value} min",
        unit: "min",
        value: Some(50.0),
        topics: &["senses"],
        ..PLAIN
    },
];

pub fn kind(id: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.id == id)
}
