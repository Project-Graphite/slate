use super::sonar::encode;
use crate::config::{Config, Place};
use serde_json::{Value, json};
use std::time::Duration;
use ureq::Agent;

fn get(url: &str) -> Result<Value, String> {
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent("slate")
        .build()
        .into();
    agent
        .get(url)
        .call()
        .and_then(|mut reply| reply.body_mut().read_json())
        .map_err(|error| error.to_string())
}

pub fn read(config: &Config) -> Option<Value> {
    let Some(place) = config.read(|settings| settings.weather.clone()) else {
        return Some(json!({"place": null}));
    };
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&timezone=auto&forecast_days=6\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
         &hourly=temperature_2m,weather_code,is_day&forecast_hours=12\
         &daily=weather_code,temperature_2m_max,temperature_2m_min",
        place.latitude, place.longitude
    );
    match get(&url) {
        Ok(forecast) => Some(shape(&place.name, &forecast)),
        Err(error) => {
            crate::log::write(&format!("weather: {error}"));
            None
        }
    }
}

fn shape(place: &str, forecast: &Value) -> Value {
    let row = |group: &str, keys: &[(&str, &str)]| {
        let group = &forecast[group];
        (0..group["time"].as_array().map_or(0, Vec::len))
            .map(|index| {
                keys.iter()
                    .map(|(name, key)| ((*name).to_owned(), group[*key][index].clone()))
                    .collect::<serde_json::Map<_, _>>()
            })
            .collect::<Vec<_>>()
    };
    let now = &forecast["current"];
    json!({
        "place": place,
        "temp": now["temperature_2m"],
        "feels": now["apparent_temperature"],
        "humidity": now["relative_humidity_2m"],
        "wind": now["wind_speed_10m"],
        "code": now["weather_code"],
        "day": now["is_day"] == 1,
        "hours": row("hourly", &[("time", "time"), ("temp", "temperature_2m"), ("code", "weather_code"), ("day", "is_day")]),
        "days": row("daily", &[("date", "time"), ("code", "weather_code"), ("high", "temperature_2m_max"), ("low", "temperature_2m_min")]),
    })
}

pub fn search(query: &str) -> Result<Value, String> {
    let found = get(&format!(
        "https://geocoding-api.open-meteo.com/v1/search?count=8&name={}",
        encode(query)
    ))?;
    Ok(found["results"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|place| {
            let region = ["admin1", "country"]
                .iter()
                .filter_map(|part| place[part].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            json!({
                "name": place["name"],
                "region": region,
                "latitude": place["latitude"],
                "longitude": place["longitude"],
            })
        })
        .collect())
}

pub fn choose(config: &Config, message: &Value) -> Result<String, String> {
    let place: Place =
        serde_json::from_value(message["place"].clone()).map_err(|error| error.to_string())?;
    let said = format!("Weather is for {} now", place.name);
    config
        .update(|settings| settings.weather = Some(place))
        .map(|()| said)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_become_rows() {
        let shaped = shape(
            "Cairo",
            &json!({"current": {"temperature_2m": 18.2, "is_day": 1},
                "hourly": {"time": ["2026-12-22T19:00"], "temperature_2m": [16.1], "weather_code": [0], "is_day": [0]},
                "daily": {"time": ["2026-12-22"], "weather_code": [3], "temperature_2m_max": [20], "temperature_2m_min": [11]}}),
        );
        assert_eq!(shaped["days"][0]["high"], 20);
        assert_eq!(shaped["day"], true);
        assert_eq!(shaped["hours"][0]["day"], 0);
    }
}
