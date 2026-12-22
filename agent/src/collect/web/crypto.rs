use super::{Kept, fetch, thin};
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::time::Duration;

const FRESH: Duration = Duration::from_secs(120);

pub static SERVICE: Service = Service {
    id: "crypto",
    name: "Crypto",
    about: "Coin prices from CoinGecko, which receives the coin names",
    group: "Web",
    help: "Coins by their CoinGecko id, one per line: the last part of the coin's page address on coingecko.com",
    page: "https://www.coingecko.com",
    many: false,
    fields: &[
        Field {
            key: "coins",
            title: "the coins",
            ask: Ask::Lines("bitcoin\nethereum\nsolana"),
            needed: true,
        },
        Field {
            key: "currency",
            title: "the currency",
            ask: Ask::Text("usd"),
            needed: false,
        },
    ],
    topics: &["crypto"],
    check,
};

fn address(account: &Account) -> Result<(String, String), String> {
    let plain = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };
    let coins = account
        .lines("coins")
        .into_iter()
        .map(str::to_ascii_lowercase)
        .take(30)
        .collect::<Vec<_>>();
    if let Some(bad) = coins.iter().find(|coin| !plain(coin)) {
        return Err(format!("{bad} is not a CoinGecko id"));
    }
    let currency = match account.text("currency") {
        "" => "usd".to_owned(),
        currency => currency.to_ascii_lowercase(),
    };
    if currency.len() > 5 || !plain(&currency) {
        return Err(format!("{currency} is not a currency"));
    }
    Ok((
        format!(
            "https://api.coingecko.com/api/v3/coins/markets?vs_currency={currency}&ids={}&sparkline=true&price_change_percentage=24h",
            coins.join(",")
        ),
        currency,
    ))
}

fn coins(answer: &Value) -> Vec<Value> {
    answer
        .as_array()
        .into_iter()
        .flatten()
        .map(|coin| {
            let week = coin["sparkline_in_7d"]["price"]
                .as_array()
                .map(|points| points.iter().filter_map(Value::as_f64).collect::<Vec<_>>())
                .unwrap_or_default();
            json!({
                "id": coin["id"],
                "symbol": coin["symbol"].as_str().unwrap_or_default().to_uppercase(),
                "name": coin["name"],
                "price": coin["current_price"],
                "percent": coin["price_change_percentage_24h"],
                "day": week[week.len().saturating_sub(24)..],
                "week": thin(&week, 60),
            })
        })
        .collect()
}

fn read(account: &Account) -> Result<Value, String> {
    let (address, currency) = address(account)?;
    let found = coins(&fetch::json(&address)?);
    if found.is_empty() {
        return Err("CoinGecko knows none of these coins".to_owned());
    }
    Ok(json!({"setup": true, "currency": currency.to_uppercase(), "coins": found, "at": now_ms()}))
}

fn check(account: &Account) -> Result<String, String> {
    let found = read(account)?["coins"].as_array().map_or(0, Vec::len);
    Ok(format!("CoinGecko answered for {found} coins"))
}

pub fn register(registry: &mut Registry) {
    registry.service(&SERVICE);
    let config = registry.config.clone();
    registry.topic("crypto", move |hub| {
        let mut kept = Kept::new();
        hub.collect("crypto", Duration::from_secs(5), move || {
            let Some(account) = config.account(SERVICE.id) else {
                return Some(json!({"setup": false}));
            };
            let key = format!("{}|{}", account.text("coins"), account.text("currency"));
            Some(kept.read(key, FRESH, || read(&account)))
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coin_keeps_its_last_day_and_a_thinner_week() {
        let prices = (0..168).collect::<Vec<_>>();
        let found = coins(
            &json!([{"id": "bitcoin", "symbol": "btc", "name": "Bitcoin", "current_price": 5.5,
            "price_change_percentage_24h": -1.0, "sparkline_in_7d": {"price": prices}}]),
        );
        assert_eq!(found[0]["symbol"], "BTC");
        assert_eq!(found[0]["day"].as_array().unwrap().len(), 24);
        assert_eq!(found[0]["day"][23], 167.0);
        assert_eq!(found[0]["week"].as_array().unwrap().len(), 60);
    }
}
