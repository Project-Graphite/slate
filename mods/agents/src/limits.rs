use crate::common::{ago, span};
use crate::sessions::files::millis;
use serde_json::{Value, json};

fn minutes(window: &Value) -> Option<u64> {
    window["minutes"].as_u64().or_else(|| {
        let name = window["name"].as_str()?.split(',').next()?;
        if name == "Week" {
            return Some(10_080);
        }
        let (count, unit) = name.split_once(' ')?;
        let count = count.parse::<u64>().ok()?;
        match unit {
            "hours" => Some(count * 60),
            "days" => Some(count * 1_440),
            _ => None,
        }
    })
}

fn window(window: &Value, read: u64, now: u64) -> Value {
    let resets = millis(&window["resets"]);
    let used = if resets.is_some_and(|resets| resets <= now) {
        0.
    } else {
        window["used"].as_f64().unwrap_or_default()
    };
    let length = minutes(window).map(|minutes| minutes * 60_000);
    let ahead = resets.filter(|resets| *resets > now);
    let mut said = match ahead {
        Some(resets) => Some(format!("Resets in {}", span(resets - now))),
        None if resets.is_some() => Some("Has reset".to_owned()),
        None => window["note"].as_str().map(str::to_owned),
    };
    let mut runs_out = false;
    if let (Some(resets), Some(length)) = (ahead, length) {
        let elapsed = read.saturating_sub(resets.saturating_sub(length));
        let out = (used > 0. && elapsed > 0)
            .then(|| read + ((100. - used).max(0.) * elapsed as f64 / used) as u64)
            .filter(|out| *out < resets);
        runs_out = out.is_some();
        let pace = match out {
            _ if used >= 100. => "Limit reached".to_owned(),
            None => "At this rate, you’ll stay within the limit until reset".to_owned(),
            Some(out) if out <= now => "Limit may already be reached".to_owned(),
            Some(out) => format!(
                "At this rate, you'll reach the limit {} before reset",
                span(resets - out)
            ),
        };
        said = said.map(|said| format!("{said}. {pace}"));
    }
    json!({
        "title": window["name"],
        "sub": said,
        "value": format!("{}%", used.round()),
        "bar": (used / 100.).clamp(0., 1.),
        "mark": ahead.zip(length).map(|(resets, length)| (1. - (resets - now) as f64 / length as f64).clamp(0., 1.)),
        "tone": (used >= 90. || runs_out).then_some("danger"),
    })
}

pub fn rows(cards: &[Value], now: u64) -> Vec<Value> {
    let mut cards = cards.iter().collect::<Vec<_>>();
    cards.sort_by_key(|card| {
        card["name"]
            .as_str()
            .and_then(|name| name.split(',').next())
    });
    let mut rows = Vec::new();
    for card in cards {
        let read = millis(&card["at"]);
        let note = card["plan"]
            .as_str()
            .map(str::to_owned)
            .into_iter()
            .chain(read.map(|read| format!("read {}", ago(now.saturating_sub(read)))))
            .collect::<Vec<_>>()
            .join(", ");
        let mut mine = vec![json!({"head": card["name"], "note": note})];
        mine.extend(
            card["windows"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|found| window(found, read.unwrap_or(now), now)),
        );
        if let Some(extra) = card["extra"].as_str() {
            let tone = extra.starts_with("Limit reached").then_some("danger");
            mine.push(json!({"title": extra, "tone": tone}));
        }
        if let Some(error) = card["error"].as_str() {
            mine.push(json!({"title": error, "tone": "danger"}));
        }
        mine.extend(
            card["details"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|detail| json!({"title": detail, "tone": "muted"})),
        );
        if let Some(agent) = card["id"].as_str().and_then(|id| id.split('@').next()) {
            for row in &mut mine {
                row["of"] = json!({"agent": agent});
            }
        }
        rows.extend(mine);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_has_a_bar_a_mark_for_the_time_gone_and_a_forecast() {
        let hour = 3_600_000;
        let now = 500_000 * hour;
        let shown = rows(
            &[
                json!({"id": "claude@0", "name": "Claude, work", "plan": "Max 5x", "at": now, "windows": [
                {"name": "5 hours", "used": 80, "resets": now + 4 * hour},
                {"name": "Week", "used": 20, "resets": now - 1}
            ], "extra": "Limit reached", "error": "old"}),
            ],
            now,
        );
        assert_eq!(
            shown[0],
            json!({"head": "Claude, work", "note": "Max 5x, read now", "of": {"agent": "claude"}})
        );
        assert_eq!(shown[1]["value"], "80%");
        assert_eq!(shown[1]["bar"], 0.8);
        assert!((shown[1]["mark"].as_f64().unwrap() - 0.2).abs() < 1e-9);
        assert_eq!(shown[1]["tone"], "danger");
        assert_eq!(
            shown[1]["sub"],
            "Resets in 4 h 0 min. At this rate, you'll reach the limit 3 h 45 min before reset"
        );
        assert_eq!(shown[2]["sub"], "Has reset");
        assert_eq!(shown[2]["value"], "0%");
        assert!(shown[2]["mark"].is_null() && shown[2]["tone"].is_null());
        assert_eq!(shown[3]["tone"], "danger");
        assert_eq!(shown[4]["title"], "old");
    }
}
