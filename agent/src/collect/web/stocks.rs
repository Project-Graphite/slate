use super::{Kept, fetch, thin};
use crate::config::Config;
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const QUOTES: &str = "https://qt.gtimg.cn/q=";
const WATCHLIST: usize = 30;
const FRESH: Duration = Duration::from_secs(15);
const CLOSED: Duration = Duration::from_secs(300);
const LINE: Duration = Duration::from_secs(60);

pub static SERVICE: Service = Service {
    id: "stocks",
    name: "Stocks",
    about: "A watchlist of shares and indexes, from Tencent's public quotes. Tencent receives the codes",
    group: "Web",
    help: "One code per line: sh or sz and six digits (sh000001), hk and five digits (hk00700), or us and the symbol (usAAPL)",
    page: "",
    many: false,
    fields: &[Field {
        key: "symbols",
        title: "the codes",
        ask: Ask::Lines("sh000001\nhk00700\nusAAPL"),
        needed: true,
    }],
    topics: &["stocks"],
    check,
};

fn code(written: &str) -> Option<String> {
    let written = written.trim();
    let (market, rest) = written.split_at_checked(2)?;
    let market = market.to_ascii_lowercase();
    let digits = |length| rest.len() == length && rest.bytes().all(|byte| byte.is_ascii_digit());
    let fits = match market.as_str() {
        "sh" | "sz" | "bj" => digits(6),
        "hk" => digits(5),
        "us" => {
            rest.starts_with(|letter: char| letter.is_ascii_alphabetic())
                && rest.len() <= 10
                && rest
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.')
        }
        _ => false,
    };
    fits.then(|| {
        if market == "us" {
            format!("us{}", rest.to_ascii_uppercase())
        } else {
            format!("{market}{rest}")
        }
    })
}

fn watchlist(account: &Account) -> Result<Vec<String>, String> {
    account
        .lines("symbols")
        .into_iter()
        .map(|line| code(line).ok_or_else(|| format!("{line} is not a stock code")))
        .take(WATCHLIST)
        .collect()
}

type Answer = (HashMap<String, Quote>, HashMap<String, bool>);

struct Quote {
    name: String,
    symbol: String,
    price: f64,
    previous: f64,
    change: f64,
    percent: f64,
    time: String,
}

fn quotes(text: &str) -> HashMap<String, Quote> {
    text.split(';')
        .filter_map(|line| {
            let (code, fields) = line.trim().strip_prefix("v_")?.split_once("=\"")?;
            let fields = fields.trim_end_matches('"').split('~').collect::<Vec<_>>();
            let number = |at: usize| fields.get(at)?.parse::<f64>().ok();
            let english = fields.get(46).filter(|name| {
                (code.starts_with("us") || code.starts_with("hk"))
                    && name.starts_with(|letter: char| letter.is_ascii_alphabetic())
            });
            Some((
                code.to_owned(),
                Quote {
                    name: english.or(fields.get(1))?.to_string(),
                    symbol: fields.get(2)?.to_string(),
                    price: number(3)?,
                    previous: number(4)?,
                    time: fields.get(30)?.to_string(),
                    change: number(31)?,
                    percent: number(32)?,
                },
            ))
        })
        .collect()
}

fn markets(text: &str) -> HashMap<String, bool> {
    text.split('|')
        .filter_map(|token| {
            let mut parts = token.split('_');
            Some((parts.next()?.to_owned(), parts.next()? == "open"))
        })
        .collect()
}

fn open(markets: &HashMap<String, bool>, code: &str) -> bool {
    let market = match &code[..2] {
        "hk" => "HK",
        "us" => "US",
        "sz" | "bj" => "SZ",
        _ => "SH",
    };
    markets.get(market).copied().unwrap_or(false)
}

fn minutes(answer: &Value, code: &str) -> Vec<f64> {
    answer["data"][code]["data"]["data"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.as_str()?.split(' ').nth(1)?.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn days(answer: &Value) -> Vec<(String, f64)> {
    let data = answer["data"]
        .as_object()
        .and_then(|data| data.values().next());
    data.and_then(|data| data["qfqday"].as_array().or_else(|| data["day"].as_array()))
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some((row[0].as_str()?.to_owned(), row[2].as_str()?.parse().ok()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn ask(address: &str) -> Result<String, String> {
    Ok(fetch::get(address, &[], fetch::PAGE, fetch::Reach::Any)?.text())
}

fn read(codes: &[String]) -> Result<Answer, String> {
    let text = ask(&format!("{QUOTES}{},marketStat", codes.join(",")))?;
    let status = text
        .split_once("v_marketStat=\"")
        .map_or("", |(_, rest)| rest.split('"').next().unwrap_or_default());
    let found = quotes(&text);
    if found.is_empty() {
        return Err("Tencent knows none of these codes".to_owned());
    }
    Ok((found, markets(status)))
}

fn check(account: &Account) -> Result<String, String> {
    let codes = watchlist(account)?;
    let (found, _) = read(&codes)?;
    let unknown = codes
        .iter()
        .filter(|code| !found.contains_key(*code))
        .cloned()
        .collect::<Vec<_>>();
    if unknown.is_empty() {
        Ok(format!("{} codes answered", codes.len()))
    } else {
        Err(format!("Tencent does not know {}", unknown.join(", ")))
    }
}

fn line(
    code: &str,
    lines: &mut HashMap<String, (Instant, Vec<f64>)>,
    answering: &mut bool,
) -> Vec<f64> {
    let old = lines.get(code);
    if let Some((at, points)) = old
        && at.elapsed() < LINE
    {
        return points.clone();
    }
    let mut points = old.map(|(_, points)| points.clone()).unwrap_or_default();
    if !*answering {
        return points;
    }
    let kind = if code.starts_with("us") {
        "UsMinute"
    } else {
        "minute"
    };
    match fetch::json(&format!(
        "https://proxy.finance.qq.com/ifzqgtimg/appstock/app/{kind}/query?code={code}"
    )) {
        Ok(answer) => points = thin(&minutes(&answer, code), 80),
        Err(_) => *answering = false,
    }
    lines.insert(code.to_owned(), (Instant::now(), points.clone()));
    points
}

fn collect(
    codes: &[String],
    lines: &mut HashMap<String, (Instant, Vec<f64>)>,
) -> Result<(Value, bool), String> {
    let (found, markets) = read(codes)?;
    let mut any_open = false;
    let mut answering = true;
    let shown = codes
        .iter()
        .filter_map(|code| {
            let quote = found.get(code)?;
            let open = open(&markets, code);
            any_open |= open;
            Some(json!({
                "code": code,
                "name": quote.name,
                "price": quote.price,
                "previous": quote.previous,
                "change": quote.change,
                "percent": quote.percent,
                "time": quote.time,
                "open": open,
                "line": line(code, lines, &mut answering),
            }))
        })
        .collect::<Vec<_>>();
    Ok((
        json!({"setup": true, "quotes": shown, "at": now_ms()}),
        any_open,
    ))
}

fn chart(config: &Config, message: &Value) -> Result<Value, String> {
    let wanted = message["code"].as_str().unwrap_or_default();
    let account = config.account(SERVICE.id).ok_or("Stocks are not set up")?;
    if !watchlist(&account)?.iter().any(|code| code == wanted) {
        return Err(format!("{wanted} is not on your list"));
    }
    let span = message["span"].as_u64().unwrap_or(30).clamp(5, 500);
    let (found, _) = read(&[wanted.to_owned()])?;
    let symbol = match found.get(wanted) {
        Some(quote) if wanted.starts_with("us") => format!("us{}", quote.symbol),
        _ => wanted.to_owned(),
    };
    let answer = fetch::json(&format!(
        "https://web.ifzq.gtimg.cn/appstock/app/fqkline/get?param={symbol},day,,,{span},qfq"
    ))?;
    let days = days(&answer);
    let (Some(first), Some(last)) = (days.first(), days.last()) else {
        return Err("There is no history for this code".to_owned());
    };
    Ok(json!({
        "from": first.0,
        "to": last.0,
        "points": days.iter().map(|day| day.1).collect::<Vec<_>>(),
    }))
}

pub fn register(registry: &mut Registry) {
    registry.service(&SERVICE);
    let config = registry.config.clone();
    let stale = Arc::new(AtomicBool::new(false));
    let (asked, hub) = (stale.clone(), registry.hub.clone());
    registry.family("stocks", &["stocks"], move |message| {
        match message["act"].as_str().unwrap_or_default() {
            "stocks.chart" => chart(&config, message),
            "stocks.refresh" => {
                asked.store(true, Ordering::Relaxed);
                hub.poke("stocks");
                Ok("Reading the prices again".into())
            }
            other => Err(format!("unknown action {other}")),
        }
    });
    let config: Arc<Config> = registry.config.clone();
    registry.topic("stocks", move |hub| {
        let mut kept = Kept::new();
        let mut lines = HashMap::new();
        let mut trading = false;
        hub.collect("stocks", FRESH, move || {
            if stale.swap(false, Ordering::Relaxed) {
                kept = Kept::new();
                lines.clear();
            }
            let Some(account) = config.account(SERVICE.id) else {
                return Some(json!({"setup": false}));
            };
            let every = if trading { FRESH } else { CLOSED };
            Some(kept.read(account.text("symbols").to_owned(), every, || {
                let (value, open) = collect(&watchlist(&account)?, &mut lines)?;
                trading = open;
                Ok(value)
            }))
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_checked_before_they_are_asked_for() {
        assert_eq!(code(" USaapl "), Some("usAAPL".to_owned()));
        assert_eq!(code("SH000001"), Some("sh000001".to_owned()));
        for bad in ["AAPL", "sh1", "hk0070", "us", "us1&q=x", "中文"] {
            assert_eq!(code(bad), None, "{bad}");
        }
    }

    #[test]
    fn once_the_day_lines_stop_answering_the_old_ones_are_shown() {
        let old = Instant::now() - LINE - Duration::from_secs(1);
        let mut lines = HashMap::from([("usAAPL".to_owned(), (old, vec![1.0, 2.0]))]);
        assert_eq!(line("usAAPL", &mut lines, &mut false), [1.0, 2.0]);
        assert!(line("usMSFT", &mut lines, &mut false).is_empty());
    }

    #[test]
    fn a_quote_its_day_and_the_market_state_are_read() {
        let mut fields = vec![String::new(); 47];
        for (at, value) in [
            (1, "苹果"),
            (2, "AAPL.OQ"),
            (3, "110.5"),
            (4, "100"),
            (30, "2026-12-22 14:45:58"),
            (31, "10.5"),
            (32, "10.5"),
            (46, "Apple Inc."),
        ] {
            fields[at] = value.to_owned();
        }
        let found = quotes(&format!(
            "v_usAAPL=\"{}\";\nv_pv_none_match=\"1\";\n",
            fields.join("~")
        ));
        let quote = &found["usAAPL"];
        assert_eq!(
            (quote.name.as_str(), quote.price, quote.percent),
            ("Apple Inc.", 110.5, 10.5)
        );
        assert_eq!(found.len(), 1);
        let states = markets("2026-12-23 03:46:13|HK_close_x|SH_close_x|US_open_x");
        assert!(open(&states, "usAAPL") && !open(&states, "hk00700") && !open(&states, "sh000001"));
        let answer =
            json!({"data": {"hk00700": {"data": {"data": ["0930 344.93 1", "0931 345 2"]}}}});
        assert_eq!(minutes(&answer, "hk00700"), [344.93, 345.0]);
        let answer = json!({"data": {"usAAPL.OQ": {"day": [["2026-12-21", "1", "2", "3", "0"]]}}});
        assert_eq!(days(&answer), [("2026-12-21".to_owned(), 2.0)]);
    }
}
