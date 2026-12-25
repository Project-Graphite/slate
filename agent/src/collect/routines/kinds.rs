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
const COMPARED: &[&str] = &["on", ">", ">=", "<", "<=", "=", "!="];
const PUSHED: &[&str] = &["on", ">", ">=", "<", "<=", "=", "!=", "stale"];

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

const fn compared(
    id: &'static str,
    title: &'static str,
    says: &'static str,
    name: &'static str,
    ops: &'static [&'static str],
    topics: &'static [&'static str],
) -> Kind {
    Kind {
        ops,
        arg: "Number or text",
        ..named(id, title, says, name, topics)
    }
}

pub const KINDS: &[Kind] = &[
    named(
        "app",
        "An app is in front",
        "{name} is in front",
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
        "An app fills the screen",
        "an app fills the screen",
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
        title: "Nobody touches the PC",
        says: "nobody has touched the PC for {value} min",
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
        name: "Empty for any battery, or part of a device name",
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
        "A device is on charge",
        "{name} is on charge",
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
        "A screen is there",
        "the screen {name} is there",
        "Part of the screen's name",
        &["monitors"],
    ),
    named(
        "sound",
        "A sound device is there",
        "the sound device {name} is there",
        "Part of the device's name",
        &["devices"],
    ),
    named(
        "music",
        "Music or video plays",
        "something plays in {name}",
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
        "agent",
        "An agent waits for you",
        "an agent waits for you in {name}",
        "Any project or agent, or part of its name",
        &["sessions", "agents", "approvals"],
    ),
    named(
        "busy",
        "An agent is working",
        "an agent is working in {name}",
        "Any project or agent, or part of its name",
        &["sessions", "agents"],
    ),
    Kind {
        id: "quota",
        title: "A plan limit is used up",
        says: "a limit of {name} is {op} {value} %",
        name: "Any plan, or part of its name",
        unit: "%",
        value: Some(80.0),
        ops: LEVELS,
        topics: &["quotas"],
        ..PLAIN
    },
    named(
        "offline",
        "The internet is gone",
        "the internet is gone",
        "",
        &[],
    ),
    Kind {
        id: "ping",
        title: "Ping is high",
        says: "the ping of {name} is {op} {value} ms",
        name: "Any target, or part of its name",
        unit: "ms",
        value: Some(150.0),
        ops: LEVELS,
        topics: &["network"],
        ..PLAIN
    },
    named(
        "website",
        "A website is down",
        "{name} is down",
        "Any site, or part of its name",
        &["websites"],
    ),
    named(
        "checks",
        "GitHub checks fail",
        "checks fail on {name}",
        "Any repository, or part of its name",
        &["github"],
    ),
    named(
        "review",
        "A review is asked of you",
        "a review waits for you in {name}",
        "Any repository, or part of its name",
        &["github"],
    ),
    named(
        "mail",
        "Mail is unread",
        "{name} has unread mail",
        "Any account, or part of its name",
        &["mail"],
    ),
    named(
        "trello",
        "A Trello card is due",
        "a card on {name} is due today",
        "Any board, or part of its name",
        &["trello"],
    ),
    named(
        "printer",
        "A printer has finished",
        "{name} has finished printing",
        "Any printer, or part of its name",
        &["printers"],
    ),
    Kind {
        id: "screentime",
        title: "Computer time today",
        says: "you used {name} for {value} min today",
        name: "Any app, or part of its name",
        unit: "min",
        value: Some(120.0),
        topics: &["screentime"],
        ..PLAIN
    },
    compared(
        "home",
        "A Home Assistant state",
        "{name} is {op} {arg}",
        "Entity, such as binary_sensor.door",
        COMPARED,
        &["home"],
    ),
    compared(
        "mqtt",
        "An MQTT value",
        "the MQTT value {name} is {op} {arg}",
        "Name of the value",
        COMPARED,
        &["mqtt"],
    ),
    compared(
        "pushed",
        "A pushed value",
        "the value {name} is {op} {arg}",
        "Name of the value",
        PUSHED,
        &["pushed"],
    ),
    named(
        "event",
        "A calendar event is on",
        "an event {name} is on",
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
        "A device senses something",
        "a device senses {name}",
        "double knock|triple knock",
        &["senses"],
    ),
    named(
        "state",
        "A device is in some state",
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
        title: "You sit for a while",
        says: "you have sat for {value} min",
        unit: "min",
        value: Some(50.0),
        topics: &["senses"],
        ..PLAIN
    },
];

pub fn kind(id: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.id == id)
}
