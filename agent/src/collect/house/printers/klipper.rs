use super::{Command, Heat, Printer, Report, degrees, encoded, fetch, file_name};
use crate::server::now_ms;
use serde_json::Value;

const ALWAYS: [&str; 8] = [
    "webhooks",
    "print_stats",
    "display_status",
    "virtual_sdcard",
    "heater_bed",
    "toolhead",
    "gcode_move",
    "print_task_config",
];
const SLOW: &str = "It did not answer";

pub struct Klipper {
    printer: Printer,
    objects: Option<Objects>,
    file: (String, Option<f64>, Option<u32>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Objects {
    extruders: Vec<String>,
    chamber: Option<String>,
    light: Option<String>,
}

pub fn pick(names: &[&str]) -> Objects {
    let number = |name: &str| match name.strip_prefix("extruder")? {
        "" => Some(0),
        rest => rest.parse::<u32>().ok(),
    };
    let mut extruders = names
        .iter()
        .filter(|name| number(name).is_some())
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    extruders.sort_by_key(|name| number(name));
    let chamber = names
        .iter()
        .find(|name| **name == "temperature_sensor cavity")
        .or_else(|| {
            names.iter().find(|name| {
                (name.starts_with("temperature_sensor ") || name.starts_with("heater_generic "))
                    && name.to_ascii_lowercase().contains("chamber")
            })
        })
        .map(|name| (*name).to_owned());
    let light = names
        .iter()
        .find(|name| {
            name.split_once(' ').is_some_and(|(kind, rest)| {
                let rest = rest.to_ascii_lowercase();
                ["output_pin", "led", "neopixel", "dotstar"].contains(&kind)
                    && ["light", "led", "lamp"]
                        .iter()
                        .any(|word| rest.contains(word))
            })
        })
        .map(|name| (*name).to_owned());
    Objects {
        extruders,
        chamber,
        light,
    }
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(160).collect())
}

pub fn read(
    status: &Value,
    objects: &Objects,
    estimate: Option<f64>,
    layers: Option<u32>,
) -> Report {
    let print = &status["print_stats"];
    let klippy = status["webhooks"]["state"].as_str().unwrap_or("ready");
    let state = match (klippy, print["state"].as_str()) {
        ("ready", Some("printing")) => "printing",
        ("ready", Some("paused")) => "paused",
        ("ready", Some("complete")) => "finished",
        ("ready", Some("cancelled")) => "cancelled",
        ("ready", Some("error")) | ("shutdown" | "error", _) => "failed",
        ("ready", _) => "idle",
        _ => "starting",
    };
    let progress = status["display_status"]["progress"]
        .as_f64()
        .or_else(|| status["virtual_sdcard"]["progress"].as_f64())
        .map(|done| done.clamp(0.0, 1.0));
    let elapsed = print["print_duration"].as_f64();
    let left = matches!(state, "printing" | "paused")
        .then(|| {
            let slicer = estimate
                .filter(|total| *total > 0.0)
                .zip(elapsed)
                .map(|(total, elapsed)| (total - elapsed).max(0.0));
            let pace = progress
                .filter(|done| *done > 0.01 && *done < 1.0)
                .zip(elapsed.filter(|elapsed| *elapsed > 0.0))
                .map(|(done, elapsed)| elapsed * (1.0 - done) / done);
            match (slicer, pace) {
                (Some(slicer), Some(pace)) => {
                    let done = progress.unwrap_or_default();
                    Some((1.0 - done) * slicer + done * pace)
                }
                (slicer, pace) => slicer.or(pace),
            }
        })
        .flatten()
        .map(|left| left.max(0.0).round() as u64);
    let active = status["toolhead"]["extruder"].as_str();
    let task = &status["print_task_config"];
    let heat = |id: &str, name: String, set: bool| {
        let found = &status[id];
        Some(Heat {
            id: id.to_owned(),
            name,
            temp: degrees(&found["temperature"])?,
            target: degrees(&found["target"]),
            set,
            ..Heat::default()
        })
    };
    let tools = objects.extruders.len();
    let mut heats = objects
        .extruders
        .iter()
        .enumerate()
        .filter_map(|(at, id)| {
            let number = id.trim_start_matches("extruder").parse().unwrap_or(0_usize);
            let name = if tools == 1 {
                "Nozzle".to_owned()
            } else {
                format!("T{number}")
            };
            let mut tool = heat(id, name, true)?;
            if task["filament_exist"][at] != false {
                tool.colour = task["filament_color_rgba"][number]
                    .as_str()
                    .and_then(|hex| hex.get(..6))
                    .map(str::to_owned);
                tool.material = text(&task["filament_type"][number]);
            }
            tool.active = tools > 1 && active == Some(id.as_str());
            Some(tool)
        })
        .collect::<Vec<_>>();
    heats.extend(heat("heater_bed", "Bed".to_owned(), true));
    if let Some(chamber) = &objects.chamber {
        heats.extend(heat(
            chamber,
            "Chamber".to_owned(),
            chamber.starts_with("heater_generic "),
        ));
    }
    let light = objects.light.as_deref().and_then(|name| {
        let found = &status[name];
        found["value"]
            .as_f64()
            .map(|value| value > 0.0)
            .or_else(|| {
                let colours = found["color_data"][0].as_array()?;
                Some(
                    colours
                        .iter()
                        .any(|one| one.as_f64().is_some_and(|one| one > 0.0)),
                )
            })
    });
    Report {
        status: state.to_owned(),
        progress: progress.map(|done| (done * 100.0).floor() as u8),
        left,
        at: now_ms(),
        layer: print["info"]["current_layer"]
            .as_u64()
            .map(|layer| layer as u32),
        layers: print["info"]["total_layer"]
            .as_u64()
            .map(|layer| layer as u32)
            .or(layers),
        file: print["filename"].as_str().and_then(file_name),
        message: match state {
            "failed" | "starting" => {
                text(&print["message"]).or_else(|| text(&status["webhooks"]["state_message"]))
            }
            _ => None,
        },
        heats,
        light,
        speed: status["gcode_move"]["speed_factor"]
            .as_f64()
            .map(|factor| (factor * 100.0).round() as u32),
        ..Report::default()
    }
}

pub fn script(command: &Command, light: Option<&str>) -> Option<String> {
    Some(match command {
        Command::Heat(id, value) => match id.split_once(' ') {
            Some((_, name)) => {
                format!("SET_HEATER_TEMPERATURE HEATER={name} TARGET={value}")
            }
            None => format!("SET_HEATER_TEMPERATURE HEATER={id} TARGET={value}"),
        },
        Command::Home => "G28".to_owned(),
        Command::Speed(percent) => format!("M220 S{percent}"),
        Command::Light(on) => {
            let (kind, name) = light?.split_once(' ')?;
            let value = u8::from(*on);
            if kind == "output_pin" {
                format!("SET_PIN PIN={name} VALUE={value}")
            } else {
                format!("SET_LED LED={name} RED={value} GREEN={value} BLUE={value} WHITE={value}")
            }
        }
        _ => return None,
    })
}

fn answered(printer: &Printer, method: &str, path: &str) -> Result<Value, String> {
    let (status, body) = printer.http(method, path, None)?;
    let found = serde_json::from_slice::<Value>(&body).ok();
    match (status, found) {
        (200, Some(mut found)) if found.get("result").is_some() => Ok(found["result"].take()),
        (200, _) | (404, None) => Err("Something answered, but not Moonraker".to_owned()),
        (status, found) => Err(found
            .and_then(|found| text(&found["error"]["message"]))
            .unwrap_or_else(|| format!("Moonraker answered {status}"))),
    }
}

impl Klipper {
    pub fn new(printer: Printer) -> Self {
        Self {
            printer,
            objects: None,
            file: Default::default(),
        }
    }

    fn objects(&mut self) -> Result<Objects, String> {
        if let Some(objects) = &self.objects {
            return Ok(objects.clone());
        }
        let found = answered(&self.printer, "GET", "/printer/objects/list")?;
        let names = found["objects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        let objects = pick(&names);
        self.objects = Some(objects.clone());
        Ok(objects)
    }

    pub fn status(&mut self) -> Result<Report, String> {
        let objects = self.objects()?;
        let query = ALWAYS
            .iter()
            .copied()
            .chain(objects.extruders.iter().map(String::as_str))
            .chain(objects.chamber.as_deref())
            .chain(objects.light.as_deref())
            .map(encoded)
            .collect::<Vec<_>>()
            .join("&");
        let found = answered(
            &self.printer,
            "GET",
            &format!("/printer/objects/query?{query}"),
        )?;
        let status = &found["status"];
        let name = status["print_stats"]["filename"]
            .as_str()
            .unwrap_or_default();
        if name != self.file.0 {
            let about = (!name.is_empty())
                .then(|| {
                    answered(
                        &self.printer,
                        "GET",
                        &format!("/server/files/metadata?filename={}", encoded(name)),
                    )
                    .ok()
                })
                .flatten()
                .unwrap_or_default();
            self.file = (
                name.to_owned(),
                about["estimated_time"].as_f64(),
                about["layer_count"].as_u64().map(|layers| layers as u32),
            );
        }
        Ok(read(status, &objects, self.file.1, self.file.2))
    }

    pub fn command(&mut self, command: &Command) -> Result<(), String> {
        let light = self.objects()?.light;
        let path = match command {
            Command::Pause => "/printer/print/pause".to_owned(),
            Command::Resume => "/printer/print/resume".to_owned(),
            Command::Stop => "/printer/print/cancel".to_owned(),
            Command::Start(file) => format!("/printer/print/start?filename={}", encoded(file)),
            other => format!(
                "/printer/gcode/script?script={}",
                encoded(&script(other, light.as_deref()).ok_or("This printer cannot do that")?)
            ),
        };
        match answered(&self.printer, "POST", &path) {
            Err(why) if why != SLOW => Err(why),
            _ => Ok(()),
        }
    }

    pub fn files(&mut self) -> Result<Vec<String>, String> {
        let found = answered(&self.printer, "GET", "/server/files/list?root=gcodes")?;
        let mut files = found
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|file| {
                Some((
                    file["modified"].as_f64().unwrap_or_default(),
                    file["path"].as_str()?.to_owned(),
                ))
            })
            .collect::<Vec<_>>();
        files.sort_by(|one, other| other.0.total_cmp(&one.0));
        Ok(files.into_iter().take(100).map(|file| file.1).collect())
    }
}

pub fn picture(printer: &Printer) -> Result<Vec<u8>, String> {
    let found = answered(printer, "GET", "/server/webcams/list")?;
    let url = found["webcams"][0]["snapshot_url"]
        .as_str()
        .filter(|url| !url.is_empty())
        .ok_or("Moonraker has no webcam set up")?;
    let url = if url.contains("://") {
        url.to_owned()
    } else {
        format!(
            "http://{}/{}",
            if printer.address.host.contains(':') {
                format!("[{}]", printer.address.host)
            } else {
                printer.address.host.clone()
            },
            url.trim_start_matches('/')
        )
    };
    fetch(printer, &url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_multi_head_printer_reads_its_heads_filament_and_time() {
        let objects = pick(&[
            "extruder1",
            "extruder",
            "extruder_stepper x",
            "temperature_sensor cavity",
            "output_pin caselight",
            "fan",
        ]);
        assert_eq!(objects.extruders, ["extruder", "extruder1"]);
        let report = read(
            &json!({
                "webhooks": {"state": "ready"},
                "print_stats": {"state": "printing", "filename": "a/Boat.gcode", "print_duration": 100.0, "info": {"current_layer": 3}},
                "display_status": {"progress": 0.5},
                "extruder": {"temperature": 210.04, "target": 210.0},
                "extruder1": {"temperature": 30.0, "target": 0.0},
                "toolhead": {"extruder": "extruder"},
                "print_task_config": {"filament_color_rgba": ["FF0000FF", "00FF00FF"], "filament_type": ["PLA", "PETG"], "filament_exist": [true, false]},
                "temperature_sensor cavity": {"temperature": 35.0},
                "output_pin caselight": {"value": 1.0},
                "gcode_move": {"speed_factor": 1.2},
            }),
            &objects,
            Some(300.0),
            Some(10),
        );
        assert_eq!(report.status, "printing");
        assert_eq!((report.progress, report.left), (Some(50), Some(150)));
        assert_eq!((report.layer, report.layers), (Some(3), Some(10)));
        assert_eq!(report.file.as_deref(), Some("Boat"));
        assert_eq!(report.heats[0].colour.as_deref(), Some("FF0000"));
        assert!(report.heats[0].active && report.heats[1].material.is_none());
        assert!(!report.heats.last().unwrap().set);
        assert_eq!((report.light, report.speed), (Some(true), Some(120)));
    }

    #[test]
    fn commands_become_the_gcode_klipper_knows() {
        assert_eq!(
            script(
                &Command::Heat("heater_generic chamber".to_owned(), 40.0),
                None
            )
            .unwrap(),
            "SET_HEATER_TEMPERATURE HEATER=chamber TARGET=40"
        );
        assert_eq!(
            script(&Command::Light(false), Some("output_pin caselight")).unwrap(),
            "SET_PIN PIN=caselight VALUE=0"
        );
        assert!(script(&Command::Light(true), None).is_none());
    }
}
