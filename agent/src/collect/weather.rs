use super::sonar::encode;
use crate::config::{Config, Place, Settings};
use serde_json::{Value, json};
use std::thread;
use std::time::Duration;
use ureq::Agent;

const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";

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

fn logged(found: Result<Value, String>) -> Option<Value> {
    found
        .inspect_err(|error| crate::log::write(&format!("weather: {error}")))
        .ok()
}

fn saved(settings: &Settings) -> Vec<Place> {
    let mut places = settings.places.clone();
    if let Some(shown) = &settings.weather
        && !places.contains(shown)
    {
        places.insert(0, shown.clone());
    }
    places
}

pub fn read(config: &Config) -> Option<Value> {
    let (shown, places) = config.read(|settings| (settings.weather.clone(), saved(settings)));
    let Some(place) = shown else {
        return Some(json!({"place": null}));
    };
    let at = format!(
        "latitude={}&longitude={}&timezone=auto",
        place.latitude, place.longitude
    );
    let url = format!(
        "{FORECAST}?{at}&forecast_days=10\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,wind_direction_10m,precipitation,uv_index,is_day,pressure_msl\
         &hourly=temperature_2m,weather_code,is_day,precipitation_probability,precipitation,wind_speed_10m,relative_humidity_2m,uv_index&forecast_hours=48\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset,uv_index_max,precipitation_sum,precipitation_probability_max,wind_speed_10m_max"
    );
    let forecast = logged(get(&url).or_else(|_| {
        thread::sleep(Duration::from_secs(15));
        get(&url)
    }))?;
    let mut shaped = shape(&place.name, &forecast);
    if let Some(air) = logged(get(&format!(
        "https://air-quality-api.open-meteo.com/v1/air-quality?{at}&current=european_aqi,pm2_5,pm10,nitrogen_dioxide,ozone,sulphur_dioxide,carbon_monoxide"
    ))) {
        shaped["air"] = json!({
            "index": air["current"]["european_aqi"],
            "fine": air["current"]["pm2_5"],
            "coarse": air["current"]["pm10"],
            "no2": air["current"]["nitrogen_dioxide"],
            "o3": air["current"]["ozone"],
            "so2": air["current"]["sulphur_dioxide"],
            "co": air["current"]["carbon_monoxide"],
        });
    }
    let list = |pick: fn(&Place) -> f64| {
        places
            .iter()
            .map(|place| pick(place).to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    let glance = (places.len() > 1)
        .then(|| {
            logged(get(&format!(
                "{FORECAST}?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day",
                list(|place| place.latitude),
                list(|place| place.longitude)
            )))
        })
        .flatten();
    shaped["places"] = beside(&places, glance.as_ref());
    Some(shaped)
}

fn beside(places: &[Place], glance: Option<&Value>) -> Value {
    places
        .iter()
        .enumerate()
        .map(|(index, place)| {
            let now = glance.map(|found| &found[index]["current"]);
            json!({
                "name": place.name,
                "latitude": place.latitude,
                "longitude": place.longitude,
                "temp": now.map(|now| &now["temperature_2m"]),
                "code": now.map(|now| &now["weather_code"]),
                "day": now.map(|now| now["is_day"] == 1),
            })
        })
        .collect()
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
        "direction": now["wind_direction_10m"],
        "rain": now["precipitation"],
        "uv": now["uv_index"],
        "pressure": now["pressure_msl"],
        "code": now["weather_code"],
        "day": now["is_day"] == 1,
        "hours": row("hourly", &[("time", "time"), ("temp", "temperature_2m"), ("code", "weather_code"), ("day", "is_day"),
            ("chance", "precipitation_probability"), ("rain", "precipitation"), ("wind", "wind_speed_10m"), ("humidity", "relative_humidity_2m"), ("uv", "uv_index")]),
        "days": row("daily", &[("date", "time"), ("code", "weather_code"), ("high", "temperature_2m_max"), ("low", "temperature_2m_min"),
            ("sunrise", "sunrise"), ("sunset", "sunset"), ("uv", "uv_index_max"), ("rain", "precipitation_sum"), ("chance", "precipitation_probability_max"), ("wind", "wind_speed_10m_max")]),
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

fn named(message: &Value) -> Result<Place, String> {
    serde_json::from_value(message["place"].clone()).map_err(|error| error.to_string())
}

fn show(settings: &mut Settings, place: Place) {
    settings.places = saved(settings);
    if !settings.places.contains(&place) {
        settings.places.push(place.clone());
    }
    settings.weather = Some(place);
}

fn remove(settings: &mut Settings, place: &Place) {
    settings.places = saved(settings);
    settings.places.retain(|known| known != place);
    if settings.weather.as_ref() == Some(place) {
        settings.weather = settings.places.first().cloned();
    }
}

pub fn choose(config: &Config, message: &Value) -> Result<String, String> {
    let place = named(message)?;
    let said = format!("Now showing weather for {}", place.name);
    config
        .update(|settings| show(settings, place))
        .map(|()| said)
        .map_err(|error| error.to_string())
}

pub fn forget(config: &Config, message: &Value) -> Result<String, String> {
    let place = named(message)?;
    let said = format!("{} is no longer saved", place.name);
    config
        .update(|settings| remove(settings, &place))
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
            &json!({"current": {"temperature_2m": 18.2, "is_day": 1, "pressure_msl": 1018.4},
                "hourly": {"time": ["2026-12-22T19:00"], "temperature_2m": [16.1], "weather_code": [0], "is_day": [0], "precipitation_probability": [40]},
                "daily": {"time": ["2026-12-22"], "weather_code": [3], "temperature_2m_max": [20], "temperature_2m_min": [11], "sunrise": ["2026-12-22T06:46"]}}),
        );
        assert_eq!(shaped["days"][0]["high"], 20);
        assert_eq!(shaped["day"], true);
        assert_eq!(shaped["pressure"], 1018.4);
        assert_eq!(shaped["hours"][0]["day"], 0);
        assert_eq!(shaped["hours"][0]["chance"], 40);
        assert_eq!(shaped["days"][0]["sunrise"], "2026-12-22T06:46");
    }

    #[test]
    fn places_are_saved_shown_and_forgotten() {
        let place = |name: &str| Place {
            name: name.to_owned(),
            latitude: 1.0,
            longitude: 2.0,
        };
        let mut settings = Settings {
            weather: Some(place("Cairo")),
            ..Default::default()
        };
        show(&mut settings, place("Oslo"));
        show(&mut settings, place("Oslo"));
        assert_eq!(settings.places, [place("Cairo"), place("Oslo")]);
        remove(&mut settings, &place("Oslo"));
        assert_eq!(settings.weather, Some(place("Cairo")));
        remove(&mut settings, &place("Cairo"));
        assert_eq!((settings.weather, settings.places.len()), (None, 0));
    }

    #[test]
    fn each_saved_place_gets_its_own_reading() {
        let place = Place {
            name: "Oslo".to_owned(),
            latitude: 1.0,
            longitude: 2.0,
        };
        let glance =
            json!([{"current": {"temperature_2m": -3.0, "weather_code": 71, "is_day": 0}}]);
        let listed = beside(std::slice::from_ref(&place), Some(&glance));
        assert_eq!(listed[0]["temp"], -3.0);
        assert_eq!(beside(&[place], None)[0]["temp"], Value::Null);
    }
}
