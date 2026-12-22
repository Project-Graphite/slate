use super::key;
use crate::config::Config;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::net::UdpSocket;
use std::time::Duration;
use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HMIDIOUT, MIDIOUTCAPSW, midiOutClose, midiOutGetDevCapsW, midiOutGetNumDevs,
    midiOutOpen, midiOutShortMsg,
};

const NOTE: &str = "note";
const CONTROL: &str = "control";
const PROGRAM: &str = "program";
const NOTE_LENGTH: Duration = Duration::from_millis(120);

fn ports() -> Vec<String> {
    (0..unsafe { midiOutGetNumDevs() })
        .filter_map(|at| {
            let mut about = MIDIOUTCAPSW::default();
            let asked = unsafe {
                midiOutGetDevCapsW(at as usize, &mut about, size_of::<MIDIOUTCAPSW>() as u32)
            };
            (asked == 0).then(|| {
                let name = about.szPname;
                let length = name
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(name.len());
                String::from_utf16_lossy(&name[..length])
            })
        })
        .collect()
}

fn port_choices() -> Vec<(String, String)> {
    ports()
        .into_iter()
        .map(|name| (name.clone(), name))
        .collect()
}

fn kinds() -> Vec<(String, String)> {
    [
        (NOTE, "Note"),
        (CONTROL, "Control change"),
        (PROGRAM, "Program change"),
    ]
    .map(|(id, name)| (id.to_owned(), name.to_owned()))
    .to_vec()
}

pub static MIDI: Service = Service {
    id: "midi",
    name: "MIDI message",
    about: "A note or control change to send with a key or a slider",
    group: "Studio",
    help: "Pick the MIDI output your program or device listens to.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "a name",
            ask: Ask::Text("Lights on"),
            needed: true,
        },
        Field {
            key: "port",
            title: "the MIDI output",
            ask: Ask::Pick(port_choices),
            needed: true,
        },
        Field {
            key: "kind",
            title: "the kind of message",
            ask: Ask::Pick(kinds),
            needed: true,
        },
        Field {
            key: "channel",
            title: "the channel, 1 to 16",
            ask: Ask::Text("1"),
            needed: false,
        },
        Field {
            key: "number",
            title: "the note, control or program number",
            ask: Ask::Text("0"),
            needed: true,
        },
        Field {
            key: "value",
            title: "the velocity or value",
            ask: Ask::Text("127"),
            needed: false,
        },
    ],
    topics: &["senders"],
    check: |account| {
        message(account, None)?;
        let port = account.text("port");
        if ports().iter().any(|known| known == port) {
            Ok(format!("{port} is there"))
        } else {
            Err(format!("{port} is not connected"))
        }
    },
};

pub static OSC: Service = Service {
    id: "osc",
    name: "OSC message",
    about: "A message to a mixer, a lighting desk or a program that speaks OSC",
    group: "Studio",
    help: "One argument on each line. {value} is a slider from 0 to 100, {level} the same from 0 to 1.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "a name",
            ask: Ask::Text("Mute channel 1"),
            needed: true,
        },
        Field {
            key: "host",
            title: "the computer or device",
            ask: Ask::Text("127.0.0.1"),
            needed: true,
        },
        Field {
            key: "port",
            title: "the port",
            ask: Ask::Text("9000"),
            needed: true,
        },
        Field {
            key: "address",
            title: "the address",
            ask: Ask::Text("/channel/1/mute"),
            needed: true,
        },
        Field {
            key: "arguments",
            title: "the arguments",
            ask: Ask::Lines("{level}"),
            needed: false,
        },
        Field {
            key: "slider",
            title: "Show a slider",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &["senders"],
    check: |account| {
        packet(account.text("address"), &account.lines("arguments"), 0)?;
        target(account)?;
        Ok("The message is ready. OSC devices send no answer".to_owned())
    },
};

fn whole(account: &Account, key: &str, usual: u8, most: u8) -> Result<u8, String> {
    let text = account.text(key).trim();
    if text.is_empty() {
        return Ok(usual);
    }
    text.parse()
        .ok()
        .filter(|number| *number <= most)
        .ok_or_else(|| format!("The {key} is a number up to {most}"))
}

fn message(account: &Account, slider: Option<f64>) -> Result<[u8; 3], String> {
    let channel = whole(account, "channel", 1, 16)?;
    if channel == 0 {
        return Err("The channel is a number from 1 to 16".to_owned());
    }
    let number = whole(account, "number", 0, 127)?;
    let value = match slider {
        Some(slider) => (slider.clamp(0., 100.) * 1.27).round() as u8,
        None => whole(account, "value", 127, 127)?,
    };
    let status = match account.text("kind") {
        NOTE => 0x90,
        CONTROL => 0xb0,
        PROGRAM => 0xc0,
        _ => return Err("Choose the kind of message".to_owned()),
    };
    Ok([status | (channel - 1), number, value])
}

fn short([status, number, value]: [u8; 3]) -> u32 {
    let value = if status & 0xf0 == 0xc0 { 0 } else { value };
    u32::from_le_bytes([status, number, value, 0])
}

fn send_midi(port: &str, message: [u8; 3]) -> Result<(), String> {
    let at = ports()
        .iter()
        .position(|known| known == port)
        .ok_or_else(|| format!("{port} is not connected"))?;
    let mut out = HMIDIOUT::default();
    if unsafe { midiOutOpen(&mut out, at as u32, None, None, CALLBACK_NULL) } != 0 {
        return Err(format!(
            "{port} could not be opened. Another program may hold it"
        ));
    }
    let mut sent = unsafe { midiOutShortMsg(out, short(message)) };
    if sent == 0 && message[0] & 0xf0 == 0x90 {
        std::thread::sleep(NOTE_LENGTH);
        sent = unsafe { midiOutShortMsg(out, short([message[0] - 0x10, message[1], 0])) };
    }
    unsafe { midiOutClose(out) };
    if sent == 0 {
        Ok(())
    } else {
        Err(format!("{port} refused the message"))
    }
}

fn padded(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(text.len() / 4 * 4 + 4, 0);
    bytes
}

fn packet(address: &str, arguments: &[&str], slider: u32) -> Result<Vec<u8>, String> {
    if !address.starts_with('/') || !address.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err("An OSC address starts with / and has no spaces".to_owned());
    }
    let mut types = String::from(",");
    let mut data = Vec::new();
    for argument in arguments {
        let number = |value: f32| value.to_be_bytes();
        match *argument {
            "{value}" => {
                types.push('f');
                data.extend(number(slider as f32));
            }
            "{level}" => {
                types.push('f');
                data.extend(number(slider as f32 / 100.));
            }
            "true" => types.push('T'),
            "false" => types.push('F'),
            text => {
                if let Ok(whole) = text.parse::<i32>() {
                    types.push('i');
                    data.extend(whole.to_be_bytes());
                } else if let Some(value) =
                    text.parse::<f32>().ok().filter(|value| value.is_finite())
                {
                    types.push('f');
                    data.extend(number(value));
                } else {
                    types.push('s');
                    data.extend(padded(text));
                }
            }
        }
    }
    let mut packet = padded(address);
    packet.extend(padded(&types));
    packet.extend(data);
    Ok(packet)
}

fn target(account: &Account) -> Result<(String, u16), String> {
    let port = account
        .text("port")
        .trim()
        .parse()
        .ok()
        .filter(|port| *port > 0)
        .ok_or("The port is a number up to 65535")?;
    Ok((account.text("host").trim().to_owned(), port))
}

fn send_osc(account: &Account, slider: u32) -> Result<(), String> {
    let bytes = packet(account.text("address"), &account.lines("arguments"), slider)?;
    let (host, port) = target(account)?;
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| socket.send_to(&bytes, (host.as_str(), port)))
        .map(drop)
        .map_err(|error| format!("It was not sent: {error}"))
}

pub fn state(config: &Config) -> Value {
    let listed = |service: &str, slider: fn(&Account) -> bool| {
        config
            .accounts(service)
            .iter()
            .map(|account| json!({"id": account.id, "name": account.text("name"), "slider": slider(account)}))
            .collect::<Vec<_>>()
    };
    json!({
        "midi": listed(MIDI.id, |account| account.text("kind") == CONTROL),
        "osc": listed(OSC.id, |account| account.on("slider")),
    })
}

pub fn act(config: &Config, request: &Value) -> Result<Value, String> {
    let action = request["act"].as_str().unwrap_or_default();
    let (service, verb) = action.split_once('.').unwrap_or_default();
    if verb == "keys" {
        return Ok(config
            .accounts(service)
            .iter()
            .map(|account| {
                let with = json!({"id": account.id, "name": account.text("name")});
                key(&format!("{service}.send"), with)
            })
            .collect());
    }
    let account = config
        .accounts(service)
        .into_iter()
        .find(|account| request["id"] == account.id.as_str())
        .ok_or("That message is no longer set up")?;
    let slider = (verb == "volume")
        .then(|| request["value"].as_f64().ok_or("a value is needed"))
        .transpose()?;
    match service {
        "midi" => send_midi(account.text("port"), message(&account, slider)?)?,
        _ => send_osc(&account, slider.unwrap_or(100.).round() as u32)?,
    }
    Ok(if slider.is_some() {
        Value::Null
    } else {
        format!("{} is sent", account.text("name")).into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Entry;

    fn saved(values: &[(&str, &str)]) -> (Config, std::path::PathBuf) {
        let folder = std::env::temp_dir().join(format!(
            "slate-senders-{}-{}",
            std::process::id(),
            values.len()
        ));
        let config = Config::at(folder.clone()).unwrap();
        config
            .update(|settings| {
                settings.services.insert(
                    "osc".into(),
                    vec![Entry {
                        id: "one".into(),
                        values: values
                            .iter()
                            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                            .collect(),
                    }],
                );
            })
            .unwrap();
        (config, folder)
    }

    #[test]
    fn an_osc_message_reaches_its_port_with_typed_arguments() {
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        listener
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        let (config, folder) = saved(&[
            ("name", "Fader"),
            ("host", "127.0.0.1"),
            ("port", &port),
            ("address", "/ch/1"),
            ("arguments", "{level}\n3\non"),
        ]);
        act(
            &config,
            &json!({"act": "osc.volume", "id": "one", "value": 50}),
        )
        .unwrap();
        let mut bytes = [0; 128];
        let length = listener.recv(&mut bytes).unwrap();
        let mut wanted = b"/ch/1\0\0\0,fis\0\0\0\0".to_vec();
        wanted.extend(0.5f32.to_be_bytes());
        wanted.extend(3i32.to_be_bytes());
        wanted.extend(b"on\0\0");
        assert_eq!(&bytes[..length], wanted);
        assert!(act(&config, &json!({"act": "osc.send", "id": "two"})).is_err());
        assert!(packet("no slash", &[], 0).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_midi_message_follows_its_kind_and_the_slider() {
        let (config, folder) = saved(&[("kind", "control"), ("channel", "2"), ("number", "7")]);
        let account = config.account("osc").unwrap();
        assert_eq!(message(&account, None).unwrap(), [0xb1, 7, 127]);
        assert_eq!(message(&account, Some(50.)).unwrap(), [0xb1, 7, 64]);
        assert_eq!(short([0xc0, 5, 9]), 0x05c0);
        assert_eq!(short([0x90, 60, 100]), 0x643c90);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
