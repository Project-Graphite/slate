use super::{Kept, fetch, time, xml};
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

const FRESH: Duration = Duration::from_secs(3_600);
const SPAN: u64 = 40 * time::DAY;
const POINTS: usize = 30;

type Series = BTreeMap<String, f64>;

pub static SERVICE: Service = Service {
    id: "rates",
    name: "Exchange rates",
    about: "Daily rates of the European Central Bank through frankfurter.dev. RUB comes from the Bank of Russia, ARS from the Central Bank of Argentina and COP from Banco de la Republica. Each receives only the dates asked for",
    group: "Web",
    help: "Three letter codes, such as EUR, USD, GBP",
    page: "https://frankfurter.dev",
    many: false,
    fields: &[
        Field {
            key: "base",
            title: "the base currency",
            ask: Ask::Text("EUR"),
            needed: false,
        },
        Field {
            key: "currencies",
            title: "the currencies",
            ask: Ask::Lines("USD\nGBP\nTRY"),
            needed: true,
        },
    ],
    topics: &["rates"],
    check,
};

fn code(written: &str) -> Result<String, String> {
    let code = written.trim().to_ascii_uppercase();
    (code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_uppercase()))
        .then_some(code)
        .ok_or_else(|| format!("{written} is not a currency code"))
}

fn wanted(account: &Account) -> Result<(String, Vec<String>), String> {
    let base = match account.text("base") {
        "" => "EUR".to_owned(),
        base => code(base)?,
    };
    let currencies = account
        .lines("currencies")
        .into_iter()
        .map(code)
        .take(20)
        .collect::<Result<_, _>>()?;
    Ok((base, currencies))
}

fn european(answer: &Value, code: &str) -> Series {
    answer["rates"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(date, rates)| Some((date.clone(), rates[code].as_f64()?)))
        .collect()
}

fn russian(text: &str) -> Result<Series, String> {
    let root = xml::parse(text)?;
    Ok(root
        .elements()
        .filter_map(|record| {
            let mut date = record.attribute("Date")?.split('.');
            let (day, month, year) = (date.next()?, date.next()?, date.next()?);
            let number = |name| {
                record
                    .child("", name)?
                    .text()
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
            };
            Some((
                format!("{year}-{month}-{day}"),
                number("Value")? / number("Nominal")?,
            ))
        })
        .collect())
}

fn argentine(answer: &Value) -> Series {
    answer["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|day| {
            let dollar = day["detalle"]
                .as_array()?
                .iter()
                .find(|rate| rate["codigoMoneda"] == "USD")?;
            Some((
                day["fecha"].as_str()?.to_owned(),
                dollar["tipoCotizacion"].as_f64()?,
            ))
        })
        .collect()
}

fn cells(row: &str) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut quoted = false;
    for letter in row.chars() {
        match letter {
            '"' => quoted = !quoted,
            ',' if !quoted => cells.push(String::new()),
            _ => cells.last_mut().expect("there is a cell").push(letter),
        }
    }
    cells
}

fn colombian(text: &str) -> Series {
    let mut rows = text.lines().map(cells);
    let head = rows.next().unwrap_or_default();
    let at = |name: &str| head.iter().position(|cell| cell.trim() == name);
    let (Some(date), Some(value)) = (at("TIME_PERIOD"), at("OBS_VALUE")) else {
        return Series::new();
    };
    rows.filter_map(|row| Some((row.get(date)?.clone(), row.get(value)?.parse().ok()?)))
        .collect()
}

fn text(address: &str) -> Result<String, String> {
    Ok(fetch::get(address, &[], fetch::PAGE, fetch::Reach::Any)?.text())
}

fn per_dollar(code: &str, europe: &Value, now: u64) -> Result<(Series, &'static str), String> {
    let (from, to) = (time::date(now - SPAN), time::date(now));
    Ok(match code {
        "RUB" => {
            let turned = |date: &str| {
                let parts = date.rsplit('-');
                parts.collect::<Vec<_>>().join("/")
            };
            let address = format!(
                "https://www.cbr.ru/scripts/XML_dynamic.asp?date_req1={}&date_req2={}&VAL_NM_RQ=R01235",
                turned(&from),
                turned(&to)
            );
            (russian(&text(&address)?)?, "Bank of Russia")
        }
        "ARS" => {
            let today = time::date(now - 3 * 3_600_000);
            let answer = fetch::json(&format!(
                "https://api.bcra.gob.ar/estadisticascambiarias/v1.0/Cotizaciones/USD?fechaDesde={from}&fechaHasta={today}"
            ))?;
            (argentine(&answer), "Central Bank of Argentina")
        }
        "COP" => {
            let address = format!(
                "https://totoro.banrep.gov.co/sdmx/rest/data/BANREP.CIE,DF_TRM,1.0/?startPeriod={from}&endPeriod={to}&dimensionAtObservation=TIME_PERIOD&detail=full&format=csv"
            );
            (colombian(&text(&address)?), "Banco de la Republica")
        }
        other => (european(europe, other), "European Central Bank"),
    })
}

fn cross(base: &Series, quote: &Series, dollar: (bool, bool)) -> Vec<(String, f64)> {
    let dates = base.keys().chain(quote.keys()).collect::<BTreeSet<_>>();
    let at = |series: &Series, is_dollar: bool, date: &String| {
        if is_dollar {
            Some(1.0)
        } else {
            series.range(..=date.clone()).next_back().map(|(_, v)| *v)
        }
    };
    dates
        .into_iter()
        .filter_map(|date| {
            let (base, quote) = (at(base, dollar.0, date)?, at(quote, dollar.1, date)?);
            (base != 0.0).then(|| (date.clone(), quote / base))
        })
        .collect()
}

fn row(code: &str, source: &str, pairs: &[(String, f64)]) -> Option<Value> {
    let (date, rate) = pairs.last()?;
    let percent = pairs
        .len()
        .checked_sub(2)
        .map(|before| (rate / pairs[before].1 - 1.0) * 100.0);
    Some(json!({
        "code": code,
        "rate": rate,
        "percent": percent,
        "date": date,
        "source": source,
        "line": pairs[pairs.len().saturating_sub(POINTS)..].iter().map(|pair| pair.1).collect::<Vec<_>>(),
    }))
}

fn read(account: &Account) -> Result<Value, String> {
    let (base, currencies) = wanted(account)?;
    let now = now_ms();
    let europe = fetch::json(&format!(
        "https://api.frankfurter.dev/v1/{}..?base=USD",
        time::date(now - SPAN)
    ))?;
    let of = |code: &str| {
        if code == "USD" {
            return Ok((Series::new(), "European Central Bank"));
        }
        let (series, source) = per_dollar(code, &europe, now)?;
        if series.is_empty() {
            return Err(format!("{source} has no rate for {code}"));
        }
        Ok((series, source))
    };
    let (from, base_source) = of(&base)?;
    let mut rows = Vec::new();
    let mut missing = Vec::new();
    for code in currencies.iter().filter(|code| **code != base) {
        match of(code) {
            Ok((series, source)) => {
                let source = if code == "USD" { base_source } else { source };
                let pairs = cross(&from, &series, (base == "USD", code == "USD"));
                rows.extend(row(code, source, &pairs));
            }
            Err(why) => missing.push(why),
        }
    }
    if rows.is_empty() {
        return Err(missing
            .into_iter()
            .next()
            .unwrap_or_else(|| "Add a currency other than the base".to_owned()));
    }
    Ok(json!({"setup": true, "base": base, "rows": rows, "missing": missing, "at": now}))
}

fn check(account: &Account) -> Result<String, String> {
    let read = read(account)?;
    match read["missing"][0].as_str() {
        Some(why) => Err(why.to_owned()),
        None => Ok(format!(
            "Read {} rates",
            read["rows"].as_array().map_or(0, Vec::len)
        )),
    }
}

pub fn register(registry: &mut Registry) {
    registry.service(&SERVICE);
    let config = registry.config.clone();
    registry.topic("rates", move |hub| {
        let mut kept = Kept::new();
        hub.collect("rates", Duration::from_secs(5), move || {
            let Some(account) = config.account(SERVICE.id) else {
                return Some(json!({"setup": false}));
            };
            let key = format!("{}|{}", account.text("base"), account.text("currencies"));
            Some(kept.read(key, FRESH, || read(&account)))
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bank_answer_becomes_a_dated_series() {
        let russia = russian(
            "<?xml version=\"1.0\" encoding=\"windows-1251\"?><ValCurs><Record Date=\"02.12.2026\"><Nominal>10</Nominal><Value>775,5</Value></Record></ValCurs>",
        )
        .unwrap();
        assert_eq!(russia["2026-12-02"], 77.55);
        let argentina = argentine(
            &json!({"results": [{"fecha": "2026-12-02", "detalle": [{"codigoMoneda": "USD", "tipoCotizacion": 1000.5}]}]}),
        );
        assert_eq!(argentina["2026-12-02"], 1000.5);
        let colombia =
            colombian("DATAFLOW,TIME_PERIOD,OBS_VALUE,NOTE\nx,2026-12-02,3900.25,\"a, b\"\n");
        assert_eq!(colombia["2026-12-02"], 3900.25);
        let europe = json!({"rates": {"2026-12-01": {"EUR": 0.8, "GBP": 0.6}}});
        assert_eq!(european(&europe, "GBP")["2026-12-01"], 0.6);
    }

    #[test]
    fn a_cross_rate_carries_the_last_value_and_shows_the_change() {
        let series = |values: &[(&str, f64)]| {
            values
                .iter()
                .map(|(date, value)| ((*date).to_owned(), *value))
                .collect::<Series>()
        };
        let euro = series(&[("01", 0.8), ("02", 0.5)]);
        let pound = series(&[("01", 0.4)]);
        let pairs = cross(&euro, &pound, (false, false));
        assert_eq!(pairs, [("01".to_owned(), 0.5), ("02".to_owned(), 0.8)]);
        let shown = row("GBP", "x", &pairs).unwrap();
        assert_eq!(shown["rate"], 0.8);
        assert!((shown["percent"].as_f64().unwrap() - 60.0).abs() < 1e-9);
        assert_eq!(cross(&euro, &Series::new(), (false, true))[0].1, 1.25);
    }
}
