use serde_json::{Map, Value, json};

pub fn domain(id: &str) -> &str {
    id.split('.').next().unwrap_or_default()
}

pub fn name_of(state: &Value) -> &str {
    state["attributes"]["friendly_name"]
        .as_str()
        .or_else(|| state["entity_id"].as_str())
        .unwrap_or_default()
}

fn percent(value: &Value, of: f64) -> Value {
    value
        .as_f64()
        .map(|value| ((value * 100.0 / of).round() as i64).into())
        .unwrap_or(Value::Null)
}

fn colour_modes(attributes: &Value) -> impl Iterator<Item = &str> {
    attributes["supported_color_modes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

pub fn reduce(state: &Value) -> Value {
    let attributes = &state["attributes"];
    let id = state["entity_id"].as_str().unwrap_or_default();
    let mut found = Map::new();
    let mut put = |key: &str, value: Value| {
        if !value.is_null() && value != false {
            found.insert(key.to_owned(), value);
        }
    };
    put("name", name_of(state).into());
    put("state", state["state"].clone());
    put("kind", attributes["device_class"].clone());
    put("unit", attributes["unit_of_measurement"].clone());
    for (key, from) in [
        ("kelvin", "color_temp_kelvin"),
        ("minKelvin", "min_color_temp_kelvin"),
        ("maxKelvin", "max_color_temp_kelvin"),
        ("position", "current_position"),
        ("tilt", "current_tilt_position"),
        ("current", "current_temperature"),
        ("target", "temperature"),
        ("low", "target_temp_low"),
        ("high", "target_temp_high"),
        ("step", "target_temp_step"),
        ("modes", "hvac_modes"),
        ("preset", "preset_mode"),
        ("presets", "preset_modes"),
        ("fan", "fan_mode"),
        ("fans", "fan_modes"),
        ("speed", "percentage"),
        ("oscillating", "oscillating"),
        ("direction", "direction"),
        ("muted", "is_volume_muted"),
        ("title", "media_title"),
        ("artist", "media_artist"),
        ("source", "source"),
        ("sources", "source_list"),
        ("options", "options"),
        ("features", "supported_features"),
        ("humidity", "current_humidity"),
        ("wanted", "humidity"),
        ("battery", "battery_level"),
    ] {
        put(key, attributes[from].clone());
    }
    put("brightness", percent(&attributes["brightness"], 255.0));
    put("volume", percent(&attributes["volume_level"], 1.0));
    put("hue", attributes["hs_color"][0].clone());
    for key in ["min", "max"] {
        let from = match domain(id) {
            "number" | "input_number" => key.to_owned(),
            "climate" | "water_heater" => format!("{key}_temp"),
            _ => continue,
        };
        put(key, attributes[from].clone());
    }
    if matches!(domain(id), "number" | "input_number") {
        put("step", attributes["step"].clone());
    }
    if domain(id) == "light" {
        put(
            "dims",
            colour_modes(attributes).any(|mode| mode != "onoff").into(),
        );
        put(
            "whites",
            colour_modes(attributes)
                .any(|mode| mode == "color_temp")
                .into(),
        );
        put(
            "colours",
            colour_modes(attributes)
                .any(|mode| matches!(mode, "hs" | "xy" | "rgb" | "rgbw" | "rgbww"))
                .into(),
        );
    }
    put("code", (!attributes["code_format"].is_null()).into());
    Value::Object(found)
}

#[derive(Debug, PartialEq)]
pub struct Call {
    pub domain: String,
    pub service: &'static str,
    pub data: Value,
    pub expect: Vec<String>,
}

pub fn guarded(state: &Value) -> bool {
    matches!(
        state["attributes"]["device_class"].as_str(),
        Some("garage" | "gate" | "door")
    )
}

pub fn plan(before: &Value, verb: &str, message: &Value) -> Result<Call, String> {
    let id = before["entity_id"].as_str().unwrap_or_default();
    let kind = domain(id);
    let name = name_of(before);
    let now = before["state"].as_str().unwrap_or_default();
    if now == "unavailable" {
        return Err(format!("{name} is not available"));
    }
    let value = &message["value"];
    let number = || {
        value
            .as_f64()
            .ok_or_else(|| "A number is needed".to_owned())
    };
    let text = || {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .ok_or_else(|| "A choice is needed".to_owned())
    };
    let verb = match (verb, kind) {
        ("toggle", "lock") => {
            if now == "locked" {
                "unlock"
            } else {
                "lock"
            }
        }
        ("toggle", "cover" | "valve") => match now {
            "opening" | "closing" => "stop",
            "open" => "close",
            "closed" => "open",
            _ => return Err(format!("Home Assistant does not know where {name} is")),
        },
        ("toggle", "vacuum") => {
            if now == "cleaning" {
                "dock"
            } else {
                "start"
            }
        }
        ("toggle", "media_player") => "play_pause",
        ("toggle", "scene" | "script") => "run",
        ("toggle", "button" | "input_button") => "press",
        ("toggle", "climate" | "water_heater") => {
            if now == "off" {
                "on"
            } else {
                "off"
            }
        }
        ("toggle", "light" | "switch" | "fan" | "input_boolean" | "automation" | "siren")
        | ("toggle", "humidifier" | "group" | "remote") => {
            if now == "on" {
                "off"
            } else {
                "on"
            }
        }
        ("toggle", _) => return Err(format!("{name} only reports a value")),
        (verb, _) => verb,
    };
    let risky = matches!(verb, "unlock" | "unlatch" | "disarm")
        || (verb == "open" && (kind == "valve" || guarded(before)))
        || (verb == "position" && (kind == "valve" || guarded(before)));
    if risky && message["held"] != true {
        return Err(format!("Hold to do this to {name}"));
    }
    let mut data = json!({"entity_id": id});
    let mut expect = Vec::new();
    let mut on = kind.to_owned();
    let service = match verb {
        "on" => {
            if !matches!(kind, "climate" | "water_heater") {
                expect = vec!["on"];
            }
            "turn_on"
        }
        "off" => {
            expect = vec!["off"];
            "turn_off"
        }
        "open" if kind == "valve" => {
            expect = vec!["open", "opening"];
            "open_valve"
        }
        "close" if kind == "valve" => {
            expect = vec!["closed", "closing"];
            "close_valve"
        }
        "stop" if kind == "valve" => "stop_valve",
        "open" => {
            expect = vec!["open", "opening"];
            "open_cover"
        }
        "close" => {
            expect = vec!["closed", "closing"];
            "close_cover"
        }
        "stop" if kind == "media_player" => "media_stop",
        "stop" if kind == "vacuum" => "stop",
        "stop" => "stop_cover",
        "position" => {
            data["position"] = number()?.round().into();
            if kind == "valve" {
                "set_valve_position"
            } else {
                "set_cover_position"
            }
        }
        "tilt" => {
            data["tilt_position"] = number()?.round().into();
            "set_cover_tilt_position"
        }
        "lock" => {
            expect = vec!["locked", "locking"];
            "lock"
        }
        "unlock" => {
            expect = vec!["unlocked", "unlocking", "open", "opening"];
            "unlock"
        }
        "unlatch" => "open",
        "run" => "turn_on",
        "press" => "press",
        "start" => "start",
        "pause" if kind == "media_player" => "media_pause",
        "pause" => "pause",
        "dock" => "return_to_base",
        "locate" => "locate",
        "play_pause" => "media_play_pause",
        "next" => "media_next_track",
        "previous" => "media_previous_track",
        "mute" => {
            data["is_volume_muted"] = (before["attributes"]["is_volume_muted"] != true).into();
            "volume_mute"
        }
        "volume" => {
            data["volume_level"] = (number()? / 100.0).clamp(0.0, 1.0).into();
            "volume_set"
        }
        "source" => {
            data["source"] = text()?.into();
            "select_source"
        }
        "brightness" => {
            data["brightness_pct"] = number()?.round().clamp(1.0, 100.0).into();
            "turn_on"
        }
        "kelvin" => {
            data["color_temp_kelvin"] = number()?.round().into();
            "turn_on"
        }
        "hue" => {
            data["hs_color"] = json!([number()?.round().clamp(0.0, 360.0), 100]);
            "turn_on"
        }
        "speed" => {
            data["percentage"] = number()?.round().clamp(0.0, 100.0).into();
            "set_percentage"
        }
        "oscillate" => {
            data["oscillating"] = (before["attributes"]["oscillating"] != true).into();
            "oscillate"
        }
        "direction" => {
            data["direction"] = text()?.into();
            "set_direction"
        }
        "mode" => {
            data["hvac_mode"] = text()?.into();
            expect = vec![text()?];
            "set_hvac_mode"
        }
        "preset" => {
            data["preset_mode"] = text()?.into();
            "set_preset_mode"
        }
        "fan" => {
            data["fan_mode"] = text()?.into();
            "set_fan_mode"
        }
        "temperature" => {
            data["temperature"] = number()?.into();
            "set_temperature"
        }
        "range" => {
            data["target_temp_low"] = message["low"].as_f64().ok_or("A number is needed")?.into();
            data["target_temp_high"] = message["high"].as_f64().ok_or("A number is needed")?.into();
            "set_temperature"
        }
        "humidity" => {
            data["humidity"] = number()?.round().into();
            "set_humidity"
        }
        "option" => {
            data["option"] = text()?.into();
            expect = vec![text()?];
            "select_option"
        }
        "number" => {
            data["value"] = number()?.into();
            "set_value"
        }
        "text" => {
            data["value"] = text()?.into();
            expect = vec![text()?];
            "set_value"
        }
        "arm_home" | "arm_away" | "arm_night" | "disarm" => {
            if let Some(code) = message["code"].as_str().filter(|code| !code.is_empty()) {
                data["code"] = code.into();
            }
            match verb {
                "arm_home" => {
                    expect = vec!["armed_home", "arming", "pending"];
                    "alarm_arm_home"
                }
                "arm_away" => {
                    expect = vec!["armed_away", "arming", "pending"];
                    "alarm_arm_away"
                }
                "arm_night" => {
                    expect = vec!["armed_night", "arming", "pending"];
                    "alarm_arm_night"
                }
                _ => {
                    expect = vec!["disarmed"];
                    "alarm_disarm"
                }
            }
        }
        other => return Err(format!("unknown request {other}")),
    };
    if matches!(kind, "group" | "input_boolean") && matches!(verb, "on" | "off") {
        "homeassistant".clone_into(&mut on);
    }
    Ok(Call {
        domain: on,
        service,
        data,
        expect: expect.into_iter().map(str::to_owned).collect(),
    })
}

pub fn describe(after: &Value, call: &Call) -> Result<String, String> {
    let name = name_of(after);
    let state = after["state"].as_str().unwrap_or_default();
    let words = state.replace('_', " ");
    if !call.expect.is_empty() && !call.expect.iter().any(|wanted| wanted == state) {
        return Err(format!(
            "Home Assistant took it, but {name} still says {words}"
        ));
    }
    let attributes = &after["attributes"];
    let kind = domain(after["entity_id"].as_str().unwrap_or_default());
    Ok(match (kind, call.service) {
        ("scene" | "script", "turn_on") => format!("{name} ran"),
        ("button" | "input_button", _) => format!("{name} was pressed"),
        (_, "set_temperature") => match attributes["temperature"].as_f64() {
            Some(degrees) => format!("{name} is set to {degrees}°"),
            None => format!("{name} is set"),
        },
        (_, "turn_on") if attributes["brightness"].is_number() => format!(
            "{name} is on at {}%",
            percent(&attributes["brightness"], 255.0)
        ),
        (_, "volume_set") => format!(
            "{name} is at {}%",
            percent(&attributes["volume_level"], 1.0)
        ),
        (_, "set_percentage") => format!("{name} is at {}%", attributes["percentage"]),
        (_, "set_cover_position" | "set_valve_position") => {
            format!(
                "{name} is at {}% and {words}",
                attributes["current_position"]
            )
        }
        ("number" | "input_number", _) => format!("{name} is {words}"),
        _ => format!("{name} is {words}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(id: &str, state: &str, attributes: Value) -> Value {
        json!({"entity_id": id, "state": state, "attributes": attributes})
    }

    #[test]
    fn a_state_keeps_only_what_the_tablet_draws() {
        let light = entity(
            "light.desk",
            "on",
            json!({"friendly_name": "Desk", "brightness": 128, "supported_color_modes": ["color_temp", "xy"], "hs_color": [30.0, 40.0], "secret": 1}),
        );
        assert_eq!(
            reduce(&light),
            json!({"name": "Desk", "state": "on", "brightness": 50, "hue": 30.0, "dims": true, "whites": true, "colours": true})
        );
    }

    #[test]
    fn opening_the_house_needs_a_hold() {
        let lock = entity("lock.front", "locked", json!({"friendly_name": "Front"}));
        assert_eq!(
            plan(&lock, "toggle", &json!({})).unwrap_err(),
            "Hold to do this to Front"
        );
        let held = plan(&lock, "toggle", &json!({"held": true})).unwrap();
        assert_eq!((held.domain.as_str(), held.service), ("lock", "unlock"));
        let garage = entity("cover.garage", "closed", json!({"device_class": "garage"}));
        assert!(plan(&garage, "toggle", &json!({})).is_err());
        assert!(plan(&garage, "position", &json!({"value": 50})).is_err());
        let blind = entity("cover.blind", "closed", json!({"device_class": "blind"}));
        assert_eq!(
            plan(&blind, "toggle", &json!({})).unwrap().service,
            "open_cover"
        );
        let alarm = entity("alarm_control_panel.house", "armed_away", json!({}));
        assert!(plan(&alarm, "disarm", &json!({"code": "1"})).is_err());
        assert!(
            plan(
                &entity("lock.back", "unavailable", json!({})),
                "lock",
                &json!({})
            )
            .is_err()
        );
    }

    #[test]
    fn the_answer_is_what_the_entity_says_afterwards() {
        let off = entity("switch.fan", "off", json!({"friendly_name": "Fan"}));
        let call = plan(&off, "toggle", &json!({})).unwrap();
        assert_eq!(
            describe(&off, &call).unwrap_err(),
            "Home Assistant took it, but Fan still says off"
        );
        let on = entity("switch.fan", "on", json!({"friendly_name": "Fan"}));
        assert_eq!(describe(&on, &call).unwrap(), "Fan is on");
        assert!(plan(&entity("sensor.t", "3", json!({})), "toggle", &json!({})).is_err());
    }
}
