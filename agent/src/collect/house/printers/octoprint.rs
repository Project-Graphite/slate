use super::{Command, Heat, Printer, Report, degrees, encoded, file_name};
use crate::server::now_ms;
use serde_json::{Value, json};

pub fn read(job: &Value, printer: Option<&Value>) -> Report {
    let said = job["state"].as_str().unwrap_or_default();
    let starts = |word: &str| said.starts_with(word);
    let completion = job["progress"]["completion"].as_f64();
    let name = ["display", "name", "path"]
        .iter()
        .find_map(|key| job["job"]["file"][key].as_str());
    let status = if starts("Error") || said.contains("after error") {
        "failed"
    } else if starts("Paus") {
        "paused"
    } else if starts("Cancel") {
        "cancelled"
    } else if [
        "Printing",
        "Starting",
        "Resuming",
        "Finishing",
        "Sending",
        "Transferring",
    ]
    .iter()
    .any(|word| starts(word))
    {
        "printing"
    } else if starts("Operational") || starts("Ready") {
        if name.is_some() && completion.is_some_and(|done| done >= 100.0) {
            "finished"
        } else {
            "idle"
        }
    } else {
        "offline"
    };
    let busy = matches!(status, "printing" | "paused");
    let elapsed = job["progress"]["printTime"].as_f64();
    let left = busy
        .then(|| {
            job["progress"]["printTimeLeft"].as_f64().or_else(|| {
                let done = completion.filter(|done| *done > 1.0 && *done < 100.0)?;
                Some(elapsed? * (100.0 - done) / done)
            })
        })
        .flatten()
        .map(|left| left.max(0.0).round() as u64);
    let temperatures = printer.map(|printer| &printer["temperature"]);
    let mut heats = Vec::new();
    if let Some(found) = temperatures.and_then(Value::as_object) {
        let tools = found.keys().filter(|key| key.starts_with("tool")).count();
        for (key, value) in found {
            let name = match key.as_str() {
                "bed" => "Bed".to_owned(),
                "chamber" => "Chamber".to_owned(),
                tool if tool.starts_with("tool") => {
                    if tools == 1 {
                        "Nozzle".to_owned()
                    } else {
                        tool.replace("tool", "T")
                    }
                }
                _ => continue,
            };
            let Some(temp) = degrees(&value["actual"]) else {
                continue;
            };
            heats.push(Heat {
                id: key.clone(),
                name,
                temp,
                target: degrees(&value["target"]),
                set: true,
                ..Heat::default()
            });
        }
        heats.sort_by_key(|heat| (!heat.id.starts_with("tool"), heat.id.clone()));
    }
    Report {
        status: status.to_owned(),
        progress: completion
            .filter(|_| !matches!(status, "idle" | "offline"))
            .map(|done| done.clamp(0.0, 100.0).floor() as u8),
        left,
        at: now_ms(),
        file: name.and_then(file_name),
        message: (status == "failed").then(|| {
            job["error"]
                .as_str()
                .unwrap_or(said)
                .chars()
                .take(160)
                .collect()
        }),
        heats,
        ..Report::default()
    }
}

fn get(printer: &Printer, path: &str) -> Result<Option<Value>, String> {
    let (status, body) = printer.http("GET", path, None)?;
    match status {
        200 => serde_json::from_slice(&body)
            .map(Some)
            .map_err(|_| "Something answered, but not OctoPrint".to_owned()),
        409 => Ok(None),
        404 => Err("Something answered, but not OctoPrint".to_owned()),
        other => Err(format!("OctoPrint answered {other}")),
    }
}

pub fn status(printer: &Printer) -> Result<Report, String> {
    let job = get(printer, "/api/job")?.ok_or("OctoPrint did not give its job")?;
    let temperatures = get(printer, "/api/printer?exclude=sd")?;
    Ok(read(&job, temperatures.as_ref()))
}

pub fn request(command: &Command) -> Option<(String, Value)> {
    let path = |path: &str| path.to_owned();
    Some(match command {
        Command::Pause => (
            path("/api/job"),
            json!({"command": "pause", "action": "pause"}),
        ),
        Command::Resume => (
            path("/api/job"),
            json!({"command": "pause", "action": "resume"}),
        ),
        Command::Stop => (path("/api/job"), json!({"command": "cancel"})),
        Command::Home => (
            path("/api/printer/printhead"),
            json!({"command": "home", "axes": ["x", "y", "z"]}),
        ),
        Command::Speed(percent) => (
            path("/api/printer/printhead"),
            json!({"command": "feedrate", "factor": (*percent).clamp(50, 200)}),
        ),
        Command::Heat(id, value) if id == "bed" => (
            path("/api/printer/bed"),
            json!({"command": "target", "target": value}),
        ),
        Command::Heat(id, value) if id == "chamber" => (
            path("/api/printer/chamber"),
            json!({"command": "target", "target": value}),
        ),
        Command::Heat(id, value) => (
            path("/api/printer/tool"),
            json!({"command": "target", "targets": {id: value}}),
        ),
        Command::Start(file) => (
            format!("/api/files/local/{}", encoded(file)),
            json!({"command": "select", "print": true}),
        ),
        Command::Light(_) => return None,
    })
}

pub fn command(printer: &Printer, command: &Command) -> Result<(), String> {
    let (path, body) = request(command).ok_or("OctoPrint has no light to switch")?;
    match printer.http("POST", &path, Some(&body))?.0 {
        200..=204 => Ok(()),
        409 => Err("The printer cannot do that right now".to_owned()),
        other => Err(format!("OctoPrint answered {other}")),
    }
}

fn gather(entries: &Value, found: &mut Vec<(u64, String)>) {
    for entry in entries.as_array().into_iter().flatten() {
        if entry["type"] == "folder" {
            gather(&entry["children"], found);
        } else if entry["type"] == "machinecode"
            && let Some(path) = entry["path"].as_str()
        {
            found.push((entry["date"].as_u64().unwrap_or_default(), path.to_owned()));
        }
    }
}

pub fn files(printer: &Printer) -> Result<Vec<String>, String> {
    let listed = get(printer, "/api/files/local?recursive=true")?.unwrap_or_default();
    let mut found = Vec::new();
    gather(&listed["files"], &mut found);
    found.sort_by(|one, other| other.cmp(one));
    Ok(found.into_iter().take(100).map(|file| file.1).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_and_its_temperatures_are_read() {
        let report = read(
            &json!({"state": "Printing from SD", "job": {"file": {"name": "cube.gcode"}}, "progress": {"completion": 25.0, "printTime": 60}}),
            Some(
                &json!({"temperature": {"bed": {"actual": 60.0, "target": 60.0}, "tool0": {"actual": 215.0, "target": 215.0}, "history": []}}),
            ),
        );
        assert_eq!(
            (report.status.as_str(), report.left),
            ("printing", Some(180))
        );
        assert_eq!(
            report
                .heats
                .iter()
                .map(|heat| heat.name.as_str())
                .collect::<Vec<_>>(),
            ["Nozzle", "Bed"]
        );
        assert_eq!(read(&json!({"state": "Offline"}), None).status, "offline");
    }

    #[test]
    fn a_nozzle_is_heated_by_its_own_name() {
        let (path, body) = request(&Command::Heat("tool1".to_owned(), 200.0)).unwrap();
        assert_eq!(path, "/api/printer/tool");
        assert_eq!(body["targets"]["tool1"], 200.0);
        assert!(request(&Command::Light(true)).is_none());
    }
}
