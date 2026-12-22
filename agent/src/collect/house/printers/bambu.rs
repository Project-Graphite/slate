use super::{Command, Filament, Heat, Printer, Report, degrees, file_name};
use crate::actions::CREATE_NO_WINDOW;
use crate::collect::house::mqtt::{Client, Options, Publication, Wire};
use crate::collect::house::web;
use crate::server::{computer_name, now_ms};
use crate::wait::until;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

const USER: &str = "bblp";
const WAIT: Duration = Duration::from_millis(800);
const FIRST_REPORT: Duration = Duration::from_secs(8);
const SILENT: Duration = Duration::from_secs(120);

pub struct Bambu {
    client: Client,
    serial: String,
    report: Report,
    heard: Instant,
    asked: u64,
}

fn number(value: &Value) -> Option<u32> {
    degrees(value).map(|number| number.max(0.0) as u32)
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.chars().take(120).collect())
}

fn heat(
    report: &mut Report,
    id: &str,
    name: &str,
    temp: Option<f64>,
    target: Option<f64>,
    set: bool,
) {
    let at = match report.heats.iter().position(|heat| heat.id == id) {
        Some(at) => at,
        None if temp.is_some() => {
            report.heats.push(Heat {
                id: id.to_owned(),
                name: name.to_owned(),
                set,
                ..Heat::default()
            });
            report.heats.sort_by_key(|heat| {
                ["nozzle", "bed", "chamber"]
                    .iter()
                    .position(|id| *id == heat.id)
            });
            report
                .heats
                .iter()
                .position(|heat| heat.id == id)
                .unwrap_or(0)
        }
        None => return,
    };
    let heat = &mut report.heats[at];
    heat.temp = temp.unwrap_or(heat.temp);
    heat.target = target.or(heat.target);
}

fn filaments(print: &Value) -> Option<Vec<Filament>> {
    let units = print["ams"]["ams"].as_array();
    let spool = &print["vt_tray"];
    let now = number(&print["ams"]["tray_now"]).or_else(|| number(&spool["tray_now"]));
    let read = |tray: &Value, place: u32| {
        Some(Filament {
            material: text(&tray["tray_type"])?,
            colour: tray["tray_color"]
                .as_str()
                .and_then(|hex| hex.get(..6))
                .map(str::to_owned),
            active: now == Some(place),
        })
    };
    if units.is_none() && spool.is_null() {
        return None;
    }
    let mut found = Vec::new();
    for unit in units.into_iter().flatten() {
        let at = number(&unit["id"]).unwrap_or_default();
        for tray in unit["tray"].as_array().into_iter().flatten() {
            let place = at * 4 + number(&tray["id"]).unwrap_or_default();
            found.extend(read(tray, place));
        }
    }
    found.extend(read(spool, 254));
    Some(found)
}

pub fn merge(report: &mut Report, message: &Value, serial: &str, now: u64) {
    let print = &message["print"];
    if !print.is_object() {
        return;
    }
    if let Some(state) = print["gcode_state"].as_str() {
        let status = match state.to_ascii_uppercase().as_str() {
            "RUNNING" => "printing",
            "PREPARE" | "SLICING" | "INIT" => "preparing",
            "PAUSE" => "paused",
            "FINISH" => "finished",
            "FAILED" => "failed",
            _ => "idle",
        };
        if status != report.status {
            if report.status == "printing"
                && let Some(left) = report.left
            {
                report.left = Some(left.saturating_sub(now.saturating_sub(report.at) / 1_000));
            }
            report.at = now;
        }
        status.clone_into(&mut report.status);
    }
    if let Some(file) = print["subtask_name"].as_str() {
        report.file = file_name(file);
    }
    if let Some(done) = number(&print["mc_percent"]) {
        report.progress = Some(done.min(100) as u8);
    }
    if let Some(minutes) = number(&print["mc_remaining_time"]) {
        report.left = Some(u64::from(minutes) * 60);
        report.at = now;
    }
    report.layer = number(&print["layer_num"]).or(report.layer);
    report.layers = number(&print["total_layer_num"]).or(report.layers);
    if let Some(error) = print["print_error"].as_u64() {
        report.message = (error != 0).then(|| format!("Error {error:08X}"));
    }
    heat(
        report,
        "nozzle",
        "Nozzle",
        degrees(&print["nozzle_temper"]),
        degrees(&print["nozzle_target_temper"]),
        true,
    );
    heat(
        report,
        "bed",
        "Bed",
        degrees(&print["bed_temper"]),
        degrees(&print["bed_target_temper"]),
        true,
    );
    if serial.starts_with("00M") || serial.starts_with("03W") {
        heat(
            report,
            "chamber",
            "Chamber",
            degrees(&print["chamber_temper"]),
            None,
            false,
        );
    }
    let packed = |value: &Value| {
        value.as_u64().map(|packed| {
            (
                Some((packed & 0xffff) as f64),
                Some((packed >> 16 & 0xffff) as f64),
            )
        })
    };
    let device = &print["device"];
    if let Some(nozzles) = device["extruder"]["info"].as_array() {
        let active = device["extruder"]["state"]
            .as_u64()
            .map_or(0, |state| state >> 4 & 0xf);
        let chosen = nozzles
            .iter()
            .find(|nozzle| nozzle["id"].as_u64() == Some(active))
            .or_else(|| nozzles.first());
        if let Some((temp, target)) = chosen.and_then(|nozzle| packed(&nozzle["temp"])) {
            heat(report, "nozzle", "Nozzle", temp, target, true);
        }
    }
    if let Some((temp, target)) = packed(&device["bed"]["info"]["temp"]) {
        heat(report, "bed", "Bed", temp, target, true);
    }
    if let Some((temp, _)) = packed(&device["ctc"]["info"]["temp"]) {
        heat(report, "chamber", "Chamber", temp, None, false);
    }
    if let Some(found) = filaments(print) {
        report.filaments = found;
    }
    for light in print["lights_report"].as_array().into_iter().flatten() {
        if light["node"] == "chamber_light" {
            report.light = Some(light["mode"] != "off");
        }
    }
    report.speed = number(&print["spd_lvl"]).or(report.speed);
    if let Some(stream) = print["ipcam"]["rtsp_url"].as_str() {
        report.stream = Some(stream.to_owned());
    }
}

pub fn request(command: &Command) -> Option<Value> {
    let print = |command: &str, param: Option<String>| {
        let mut body = json!({"print": {"sequence_id": "0", "command": command}});
        if let Some(param) = param {
            body["print"]["param"] = param.into();
        }
        body
    };
    Some(match command {
        Command::Pause => print("pause", None),
        Command::Resume => print("resume", None),
        Command::Stop => print("stop", None),
        Command::Home => print("gcode_line", Some("G28\n".to_owned())),
        Command::Speed(level) => print("print_speed", Some((*level).clamp(1, 4).to_string())),
        Command::Heat(id, value) => {
            let code = match id.as_str() {
                "nozzle" => "M104",
                "bed" => "M140",
                _ => return None,
            };
            print("gcode_line", Some(format!("{code} S{value}\n")))
        }
        Command::Light(on) => json!({"system": {
            "sequence_id": "0", "command": "ledctrl", "led_node": "chamber_light",
            "led_mode": if *on { "on" } else { "off" },
            "led_on_time": 500, "led_off_time": 500, "loop_times": 0, "interval_time": 0,
        }}),
        Command::Start(_) => return None,
    })
}

impl Bambu {
    pub fn connect(printer: Printer) -> Result<Self, String> {
        let account = printer.account();
        let serial = account.text("serial").to_ascii_uppercase();
        if serial.is_empty() || !serial.chars().all(|letter| letter.is_ascii_alphanumeric()) {
            return Err("Add the printer's serial number".to_owned());
        }
        let code = printer.key.clone().ok_or("Add the printer's access code")?;
        let mut address = printer.address.clone();
        address.secure = true;
        let line = web::open(account, &address, "")?;
        let mut client = Client::connect(
            Wire::Stream(Box::new(line)),
            &Options {
                client: format!(
                    "slate-{}-{}-{}",
                    computer_name(),
                    account.id,
                    now_ms() % 10_000
                ),
                user: USER.to_owned(),
                password: Some(code),
                keep_alive: 30,
                clean: true,
                will: None,
            },
        )
        .map_err(|why| {
            if why.contains("password") {
                "The printer refused the access code".to_owned()
            } else {
                why
            }
        })?;
        client.subscribe(&[format!("device/{serial}/report")])?;
        let mut bambu = Self {
            client,
            serial,
            report: Report::default(),
            heard: Instant::now(),
            asked: 0,
        };
        bambu.ask_everything()?;
        Ok(bambu)
    }

    fn publish(&mut self, body: &Value) -> Result<(), String> {
        self.client.publish(&Publication {
            topic: format!("device/{}/request", self.serial),
            payload: body.to_string().into_bytes(),
            qos: 0,
            retain: false,
        })
    }

    fn ask_everything(&mut self) -> Result<(), String> {
        self.asked = now_ms();
        self.publish(&json!({"pushing": {"sequence_id": "0", "command": "pushall", "version": 1, "push_target": 1}}))
    }

    fn hear(&mut self, patience: Duration) -> Result<(), String> {
        if let Some(message) = self.client.receive(patience)?
            && let Ok(body) = serde_json::from_slice::<Value>(&message.payload)
        {
            merge(&mut self.report, &body, &self.serial, now_ms());
            self.heard = Instant::now();
        }
        Ok(())
    }

    pub fn status(&mut self) -> Result<Report, String> {
        let end = Instant::now() + FIRST_REPORT;
        while self.report.status.is_empty() {
            self.hear(WAIT)?;
            if Instant::now() > end {
                return Err("The printer sent no report. Check the serial number".to_owned());
            }
        }
        self.hear(WAIT)?;
        if self.heard.elapsed() > SILENT {
            return Err("The printer stopped sending reports".to_owned());
        }
        Ok(self.report.clone())
    }

    pub fn command(&mut self, command: &Command) -> Result<(), String> {
        let body = request(command).ok_or("The printer cannot do that over the network")?;
        self.publish(&body)?;
        if now_ms().saturating_sub(self.asked) > 5_000 {
            self.ask_everything()?;
        }
        Ok(())
    }
}

pub fn login(code: &str) -> [u8; 80] {
    let mut packet = [0; 80];
    packet[..4].copy_from_slice(&0x40_u32.to_le_bytes());
    packet[4..8].copy_from_slice(&0x3000_u32.to_le_bytes());
    packet[16..20].copy_from_slice(USER.as_bytes());
    let length = code.len().min(32);
    packet[48..48 + length].copy_from_slice(&code.as_bytes()[..length]);
    packet
}

pub fn pictures(line: &mut (impl Read + Write), code: &str) -> Result<Vec<u8>, String> {
    let lost = |_| "The camera closed the connection".to_owned();
    line.write_all(&login(code)).map_err(lost)?;
    line.flush().map_err(lost)?;
    let mut fresh = false;
    for _ in 0..5 {
        let mut header = [0; 16];
        line.read_exact(&mut header).map_err(lost)?;
        let size = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
        if size == 0 || size > super::LARGEST_PICTURE {
            break;
        }
        let mut picture = vec![0; size];
        line.read_exact(&mut picture).map_err(lost)?;
        if picture.starts_with(&[0xff, 0xd8]) {
            if fresh {
                return Ok(picture);
            }
            fresh = true;
        }
    }
    Err("The camera did not give a picture".to_owned())
}

fn stream(host: &str, code: &str) -> Result<Vec<u8>, String> {
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    let url = format!(
        "rtsps://{USER}:{}@{host}:322/streaming/live/1",
        super::encoded(code)
    );
    let mut running = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "quiet",
            "-rtsp_transport",
            "tcp",
            "-tls_verify",
            "0",
            "-i",
        ])
        .arg(url)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale='min(960,iw)':-2",
            "-f",
            "image2pipe",
            "-c:v",
            "mjpeg",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| "This camera needs ffmpeg installed on the PC".to_owned())?;
    let mut output = running.stdout.take().ok_or("ffmpeg gave no output")?;
    let reading = thread::spawn(move || {
        let mut picture = Vec::new();
        output.read_to_end(&mut picture).map(|_| picture)
    });
    if !until(Duration::from_secs(10), || {
        !matches!(running.try_wait(), Ok(None))
    }) {
        running.kill().map_err(|error| error.to_string())?;
    }
    reading
        .join()
        .map_err(|_| "ffmpeg gave no picture".to_owned())?
        .map_err(|error| error.to_string())
}

pub fn picture(printer: &Printer, rtsp: Option<&str>) -> Result<Vec<u8>, String> {
    let code = printer
        .key
        .as_deref()
        .ok_or("Add the printer's access code")?;
    match rtsp {
        Some("disable") => Err("Turn on LAN mode liveview on the printer".to_owned()),
        Some(_) => stream(&printer.address.host, code),
        None => {
            let mut address = printer.address.clone();
            address.secure = true;
            address.port = if printer.address.port == 8883 {
                6000
            } else {
                printer.address.port
            };
            let mut line = web::open(printer.account(), &address, "")?;
            pictures(&mut line, code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_reports_build_on_one_another() {
        let mut report = Report::default();
        merge(
            &mut report,
            &json!({"print": {
                "gcode_state": "RUNNING", "mc_percent": 10, "mc_remaining_time": "90", "nozzle_temper": 220.0, "nozzle_target_temper": 220,
                "bed_temper": 60.0, "chamber_temper": 5, "lights_report": [{"node": "chamber_light", "mode": "on"}],
                "ams": {"tray_now": "1", "ams": [{"id": "0", "tray": [{"id": "0", "tray_type": "PLA", "tray_color": "FF0000FF"}, {"id": "1", "tray_type": "PETG"}]}]},
            }}),
            "01S",
            1_000,
        );
        merge(
            &mut report,
            &json!({"print": {"layer_num": 4}}),
            "01S",
            2_000,
        );
        assert_eq!(
            (report.status.as_str(), report.progress, report.left),
            ("printing", Some(10), Some(5_400))
        );
        assert_eq!((report.layer, report.light), (Some(4), Some(true)));
        assert_eq!(
            report
                .heats
                .iter()
                .map(|heat| heat.id.as_str())
                .collect::<Vec<_>>(),
            ["nozzle", "bed"]
        );
        assert!(report.filaments[1].active && !report.filaments[0].active);
        merge(
            &mut report,
            &json!({"print": {"gcode_state": "PAUSE"}}),
            "01S",
            61_000,
        );
        assert_eq!(report.left, Some(5_340));
    }

    #[test]
    fn a_dual_nozzle_printer_packs_target_and_reading_together() {
        let mut report = Report::default();
        merge(
            &mut report,
            &json!({"print": {"device": {"extruder": {"state": 16, "info": [{"id": 0, "temp": 30}, {"id": 1, "temp": 14418140}]}}}}),
            "094",
            0,
        );
        assert_eq!(
            (report.heats[0].temp, report.heats[0].target),
            (220.0, Some(220.0))
        );
    }

    #[test]
    fn commands_go_out_as_the_printer_expects_them() {
        let heat = request(&Command::Heat("bed".to_owned(), 60.0)).unwrap();
        assert_eq!(heat["print"]["param"], "M140 S60\n");
        assert_eq!(
            request(&Command::Light(true)).unwrap()["system"]["led_mode"],
            "on"
        );
        assert!(request(&Command::Start("a".to_owned())).is_none());
    }

    #[test]
    fn the_stale_first_camera_picture_is_skipped() {
        struct Fake(std::io::Cursor<Vec<u8>>, Vec<u8>);
        impl Read for Fake {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                self.0.read(buffer)
            }
        }
        impl Write for Fake {
            fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
                self.1.extend_from_slice(buffer);
                Ok(buffer.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut stream = Vec::new();
        for picture in [[0xff, 0xd8, 1], [0xff, 0xd8, 2]] {
            stream.extend(3_u32.to_le_bytes());
            stream.extend([0; 12]);
            stream.extend(picture);
        }
        let mut fake = Fake(std::io::Cursor::new(stream), Vec::new());
        assert_eq!(pictures(&mut fake, "12345678").unwrap(), [0xff, 0xd8, 2]);
        assert_eq!(fake.1.len(), 80);
        assert_eq!(&fake.1[16..20], b"bblp");
        assert_eq!(&fake.1[48..56], b"12345678");
    }
}
