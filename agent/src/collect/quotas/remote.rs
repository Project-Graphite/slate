use super::engine::{Outcome, get_json, iso_ms, span, unrecognized, window};
use serde_json::{Value, json};
use ureq::Agent;

pub const GROK: &str = "https://cli-chat-proxy.grok.com/v1";
pub const OLLAMA: &str = "https://ollama.com";
pub const ZAI: &str = "https://api.z.ai";
pub const MINIMAX: [&str; 2] = ["https://www.minimax.io", "https://api.minimax.io"];
pub const MINIMAX_CHINA: [&str; 2] = ["https://api.minimaxi.com", "https://www.minimaxi.com"];
pub const MISTRAL: &str = "https://api.mistral.ai";
pub const CLINE: &str = "https://api.cline.bot/api/v1";
const GROK_HEADERS: [(&str, &str); 1] = [("x-xai-token-auth", "xai-grok-cli")];
const MARGIN: u64 = 60_000;

fn card(id: &str, name: &str, plan: Value, now: u64, windows: Vec<Value>, extra: Value) -> Value {
    json!({"id": id, "name": name, "plan": plan, "at": now, "windows": windows, "extra": extra})
}

pub fn grok_sign_in(file: &Value, now: u64) -> Result<Option<(String, &'static str)>, String> {
    let mut expired = false;
    let mut best: Option<(bool, u64, String, &str)> = None;
    for (name, entry) in file.as_object().into_iter().flatten() {
        let current = name.starts_with("https://auth.x.ai::");
        if !current && name != "https://accounts.x.ai/sign-in" {
            continue;
        }
        let Some(token) = entry["key"].as_str().filter(|token| {
            !token.is_empty() && !token.starts_with("xai-") && !token.contains([';', ':'])
        }) else {
            continue;
        };
        let Some(expires) = entry["expires_at"]
            .as_str()
            .or_else(|| entry["expiresAt"].as_str())
            .and_then(iso_ms)
        else {
            continue;
        };
        if expires < now + MARGIN {
            expired = true;
            continue;
        }
        let plan = match entry["auth_mode"].as_str() {
            Some(mode) if mode.eq_ignore_ascii_case("oidc") => "SuperGrok",
            _ => "Grok",
        };
        if best
            .as_ref()
            .is_none_or(|best| (current, expires) > (best.0, best.1))
        {
            best = Some((current, expires, token.to_owned(), plan));
        }
    }
    match best {
        Some((_, _, token, plan)) => Ok(Some((token, plan))),
        None if expired => Err("The sign-in expired. It renews when Grok runs".to_owned()),
        None => Ok(None),
    }
}

pub fn grok_plan(agent: &Agent, base: &str, token: &str) -> Option<String> {
    let reply = get_json(
        agent,
        &format!("{base}/settings"),
        token,
        &GROK_HEADERS,
        "Grok",
    )
    .ok()?;
    reply["subscription_tier_display"]
        .as_str()
        .or_else(|| reply["subscriptionTierDisplay"].as_str())
        .map(str::to_owned)
}

pub fn grok(agent: &Agent, base: &str, token: &str, plan: &str, now: u64) -> Outcome {
    let url = format!("{base}/billing?format=credits");
    let reply = match get_json(agent, &url, token, &GROK_HEADERS, "Grok") {
        Ok(reply) => reply,
        Err(other) => return other,
    };
    let config = &reply["config"];
    let cap = config["onDemandCap"]["val"]
        .as_f64()
        .filter(|cap| *cap > 0.);
    let used = config["creditUsagePercent"]
        .as_f64()
        .or_else(|| Some(config["onDemandUsed"]["val"].as_f64()? / cap? * 100.));
    let current = &config["currentPeriod"];
    let (start, end) = if current["end"].is_string() {
        (&current["start"], &current["end"])
    } else {
        (&config["billingPeriodStart"], &config["billingPeriodEnd"])
    };
    let minutes = start
        .as_str()
        .and_then(iso_ms)
        .zip(end.as_str().and_then(iso_ms))
        .and_then(|(start, end)| end.checked_sub(start))
        .map(|length| length / 60_000)
        .filter(|minutes| *minutes > 0);
    let prepaid = &config["prepaidBalance"]["val"];
    let prepaid = prepaid
        .as_f64()
        .or_else(|| prepaid.as_str()?.parse().ok())
        .filter(|cents| *cents >= 0.);
    if used.is_none() && prepaid.is_none() {
        return unrecognized("Grok");
    }
    let name = match minutes.map(|minutes| minutes / 1_440) {
        Some(6..=8) => "Week",
        Some(27..=32) => "Month",
        _ => "Credits",
    };
    let windows = used
        .map(|used| window(name, used.clamp(0., 100.), end.clone(), minutes))
        .into_iter()
        .collect();
    let mut extra = config["productUsage"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|product| {
            let used = product["usagePercent"].as_f64().filter(|used| *used > 0.)?;
            Some(format!("{} {used:.0}%", product["product"].as_str()?))
        })
        .collect::<Vec<_>>();
    extra.extend(prepaid.map(|cents| format!("Prepaid ${:.2}", cents / 100.)));
    let extra = (!extra.is_empty()).then(|| extra.join(", "));
    Outcome::Read(card(
        "grok",
        "Grok",
        plan.into(),
        now,
        windows,
        extra.into(),
    ))
}

pub fn ollama(agent: &Agent, base: &str, key: &str, now: u64) -> Outcome {
    let reply = match get_json(agent, &format!("{base}/api/balance"), key, &[], "Ollama") {
        Ok(reply) => reply,
        Err(other) => return other,
    };
    let included = &reply["included"];
    let mut plan = None;
    let mut windows = Vec::new();
    match (
        included["allowance_usd"]
            .as_f64()
            .filter(|allowance| *allowance > 0.),
        included["balance_usd"].as_f64(),
    ) {
        (Some(allowance), Some(left)) => {
            let from = included["period"]["from"].as_str().and_then(iso_ms);
            let until = &included["period"]["until"];
            let minutes = from
                .zip(until.as_str().and_then(iso_ms))
                .and_then(|(from, until)| until.checked_sub(from))
                .map(|length| length / 60_000);
            windows.push(window(
                &minutes.map_or_else(|| "Credits".to_owned(), span),
                ((allowance - left) / allowance * 100.).clamp(0., 100.),
                until.clone(),
                minutes,
            ));
            plan = Some(format!("${left:.2} left"));
        }
        _ => {
            for (key, name, minutes) in [
                ("session", "Session", None),
                ("weekly", "Week", Some(10_080)),
            ] {
                if let Some(left) = included[key]["remaining_percent"].as_f64() {
                    windows.push(window(
                        name,
                        (100. - left).clamp(0., 100.),
                        included[key]["resets_at"].clone(),
                        minutes,
                    ));
                }
            }
        }
    }
    let purchased = reply["purchased"]["balance_usd"].as_f64();
    if windows.is_empty() && purchased.is_none() {
        return unrecognized("Ollama");
    }
    let extra = purchased
        .filter(|usd| *usd > 0. || windows.is_empty())
        .map(|usd| format!("Purchased ${usd:.2}"));
    Outcome::Read(card(
        "ollama",
        "Ollama",
        plan.into(),
        now,
        windows,
        extra.into(),
    ))
}

pub fn zai(agent: &Agent, base: &str, key: &str, now: u64) -> Outcome {
    let url = format!("{base}/api/monitor/usage/quota/limit");
    let reply = match get_json(agent, &url, key, &[], "Z.ai") {
        Ok(reply) => reply,
        Err(other) => return other,
    };
    let limits = reply["data"]["limits"].as_array();
    let windows = [(3, 60), (6, 10_080)]
        .into_iter()
        .filter_map(|(unit, each)| {
            let limit = limits?.iter().find(|limit| limit["unit"] == unit)?;
            let minutes = limit["number"]
                .as_u64()
                .unwrap_or(if unit == 3 { 5 } else { 1 })
                * each;
            Some(window(
                &span(minutes),
                limit["percentage"].as_f64()?.clamp(0., 100.),
                limit["nextResetTime"].clone(),
                Some(minutes),
            ))
        })
        .collect::<Vec<_>>();
    if windows.is_empty() {
        return unrecognized("Z.ai");
    }
    let plan = reply["data"]["level"].clone();
    Outcome::Read(card("zai", "Z.ai", plan, now, windows, Value::Null))
}

fn minimax_window(model: &Value, prefix: &str, mut minutes: u64, ends: &str) -> Option<Value> {
    let number = |field: &str| model[format!("{prefix}_{field}")].as_f64();
    if number("quota").is_some_and(|quota| quota <= 0.) || number("status") == Some(3.) {
        return None;
    }
    let left = number("remaining_percent").or_else(|| {
        let count = number("remaining_count").or_else(|| number("usage_count"))?;
        Some(count / number("total_count").filter(|total| *total > 0.)? * 100.)
    })?;
    if prefix == "current_interval"
        && let Some(length) = model["end_time"]
            .as_u64()
            .zip(model["start_time"].as_u64())
            .and_then(|(end, start)| end.checked_sub(start))
            .filter(|length| *length >= 60_000)
    {
        minutes = length / 60_000;
    }
    Some(window(
        &span(minutes),
        (100. - left).clamp(0., 100.),
        model[ends].clone(),
        Some(minutes),
    ))
}

pub fn minimax(agent: &Agent, hosts: &[&str], key: &str, now: u64) -> Outcome {
    let mut last = Outcome::Failed("MiniMax could not be read".to_owned());
    for host in hosts {
        let url = format!("{host}/v1/token_plan/remains");
        let reply = match get_json(agent, &url, key, &[], "MiniMax") {
            Ok(reply) => reply,
            Err(other @ (Outcome::Offline(_) | Outcome::Failed(_) | Outcome::Refused(_))) => {
                last = other;
                continue;
            }
            Err(other) => return other,
        };
        match reply["base_resp"]["status_code"].as_i64() {
            None | Some(0) => {}
            Some(1004 | 2049) => {
                last = Outcome::Refused("MiniMax did not accept the API key".to_owned());
                continue;
            }
            Some(code) => return Outcome::Failed(format!("MiniMax answered with status {code}")),
        }
        let Some(models) = reply["model_remains"].as_array() else {
            return unrecognized("MiniMax");
        };
        let tightest = models
            .iter()
            .map(|model| {
                [
                    minimax_window(model, "current_interval", 300, "end_time"),
                    minimax_window(model, "current_weekly", 10_080, "weekly_end_time"),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
            })
            .max_by(|a, b| {
                let most = |windows: &[Value]| {
                    windows
                        .iter()
                        .filter_map(|window| window["used"].as_f64())
                        .fold(-1., f64::max)
                };
                most(a).total_cmp(&most(b))
            })
            .unwrap_or_default();
        let plan = ["current_subscribe_title", "plan_name", "subscribe_title"]
            .iter()
            .find_map(|key| reply[*key].as_str())
            .into();
        return Outcome::Read(card("minimax", "MiniMax", plan, now, tightest, Value::Null));
    }
    last
}

pub fn vibe(agent: &Agent, base: &str, key: &str, now: u64) -> Outcome {
    let subscription = match get_json(
        agent,
        &format!("{base}/v1/billing/subscription"),
        key,
        &[],
        "Mistral Vibe",
    ) {
        Ok(reply) => reply,
        Err(other @ (Outcome::Offline(_) | Outcome::Refused(_) | Outcome::Limited(_))) => {
            return other;
        }
        Err(_) => Value::Null,
    };
    let url = format!("{base}/v1/billing/budget");
    let reply = match get_json(agent, &url, key, &[], "Mistral Vibe") {
        Ok(reply) => reply,
        Err(other) => return other,
    };
    let budget = &reply["vibe_budget"];
    let used = budget["usage_percentage"].as_f64();
    if used.is_none() && !budget["reset_at"].is_string() {
        return unrecognized("Mistral Vibe");
    }
    let payg = budget["payg_enabled"]
        .as_bool()
        .or_else(|| subscription["vibe_payg_enabled"].as_bool())
        == Some(true);
    let windows = used
        .map(|used| {
            window(
                "Month",
                used.clamp(0., 100.),
                budget["reset_at"].clone(),
                Some(43_200),
            )
        })
        .into_iter()
        .collect();
    let extra = payg.then_some("Pay as you go").into();
    let plan = subscription["plan_name"].clone();
    Outcome::Read(card("vibe", "Mistral Vibe", plan, now, windows, extra))
}

pub struct Cline {
    pub token: String,
    pub account: String,
}

pub fn cline_sign_in(file: &Value, now: u64) -> Result<Option<Cline>, String> {
    let auth = &file["providers"]["cline"]["settings"]["auth"];
    let token = auth["accessToken"].as_str().unwrap_or_default().trim();
    let token = token.strip_prefix("workos:").unwrap_or(token).trim();
    if token.is_empty() {
        return Err("Sign in to Cline on this PC".to_owned());
    }
    if auth["expiresAt"]
        .as_u64()
        .is_some_and(|expires| expires <= now)
    {
        return Err("The Cline sign-in expired. Sign in again with the Cline CLI".to_owned());
    }
    let account = auth["accountId"].as_str().unwrap_or_default().trim();
    if account.is_empty()
        || !account
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
    {
        return Err("The Cline sign-in names no account".to_owned());
    }
    Ok(Some(Cline {
        token: token.to_owned(),
        account: account.to_owned(),
    }))
}

fn cline_data(mut reply: Value) -> Value {
    if reply["success"] == true {
        reply["data"].take()
    } else {
        reply
    }
}

pub fn cline_plan(agent: &Agent, base: &str, token: &str) -> Option<String> {
    let reply = get_json(agent, &format!("{base}/users/me/plan"), token, &[], "Cline").ok()?;
    let plan = &cline_data(reply)["plan"];
    ["displayName", "name", "id"]
        .iter()
        .find_map(|key| plan[*key].as_str())
        .map(str::to_owned)
}

pub fn cline(agent: &Agent, base: &str, sign_in: &Cline, plan: Option<&str>, now: u64) -> Outcome {
    let url = format!("{base}/users/{}/balance", sign_in.account);
    let reply = match get_json(agent, &url, &sign_in.token, &[], "Cline") {
        Ok(reply) => reply,
        Err(other) => return other,
    };
    let Some(balance) = cline_data(reply)["balance"].as_f64() else {
        return unrecognized("Cline");
    };
    let extra = format!("${:.2} left", balance / 1_000_000.).into();
    Outcome::Read(card("cline", "Cline", plan.into(), now, Vec::new(), extra))
}

pub fn command_code(state: &Value, written: u64) -> Option<Value> {
    let overview = &state["accountCache"]["result"]["overview"];
    let windows = [("fiveHour", "5 hours", 300), ("weekly", "Week", 10_080)]
        .into_iter()
        .filter_map(|(key, name, minutes)| {
            let limit = &overview["windowLimits"][key];
            let cap = limit["cap"].as_f64().filter(|cap| *cap > 0.)?;
            Some(window(
                name,
                (limit["used"].as_f64()? / cap * 100.).clamp(0., 100.),
                limit["resetAt"].clone(),
                Some(minutes),
            ))
        })
        .collect::<Vec<_>>();
    let credits = overview["credits"]["monthlyCredits"].as_f64();
    let subscription = &overview["subscription"];
    if windows.is_empty() && credits.is_none() && subscription.is_null() {
        return None;
    }
    let plan = subscription["planId"].as_str().map(|plan| {
        plan.split('-')
            .map(super::capital)
            .collect::<Vec<_>>()
            .join(" ")
    });
    let extra = credits.map(|left| format!("{} credits left", (left * 100.).round() / 100.));
    Some(card(
        "commandcode",
        "Command Code",
        plan.into(),
        state["accountCache"]["fetchedAt"]
            .as_u64()
            .unwrap_or(written),
        windows,
        extra.into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::engine::{agent, fake};
    use super::*;

    fn read(outcome: Outcome) -> Value {
        match outcome {
            Outcome::Read(card) => card,
            _ => panic!("not read"),
        }
    }

    fn serve(bodies: &[Value]) -> String {
        fake::serve(
            bodies
                .iter()
                .map(|body| (200, "", body.to_string()))
                .collect(),
        )
    }

    #[test]
    fn grok_takes_the_newest_usable_sign_in_and_reads_credits() {
        let now = 1_800_000_000_000;
        let file = json!({
            "https://auth.x.ai::a": {"key": "old", "expires_at": "2027-01-16T00:00:00Z"},
            "https://auth.x.ai::b": {"key": "new", "expires_at": "2027-02-01T00:00:00Z", "auth_mode": "oidc"},
            "https://elsewhere": {"key": "no", "expires_at": "2028-01-01T00:00:00Z"}
        });
        assert_eq!(
            grok_sign_in(&file, now).unwrap(),
            Some(("new".to_owned(), "SuperGrok"))
        );
        assert!(grok_sign_in(&file, 2_000_000_000_000).is_err());
        let url = serve(&[json!({"config": {"creditUsagePercent": 30,
            "currentPeriod": {"start": "2027-01-11T00:00:00Z", "end": "2027-01-18T00:00:00Z"},
            "prepaidBalance": {"val": 450}}})]);
        let card = read(grok(&agent(), &url, "made-up", "Grok", now));
        assert_eq!(card["windows"][0]["name"], "Week");
        assert_eq!(card["extra"], "Prepaid $4.50");
    }

    #[test]
    fn key_providers_read_their_windows() {
        let url = serve(&[
            json!({"included": {"allowance_usd": 20, "balance_usd": 15}, "purchased": {"balance_usd": 2}}),
        ]);
        let card = read(ollama(&agent(), &url, "made-up", 1));
        assert_eq!(card["windows"][0]["used"], 25.);
        assert_eq!(card["extra"], "Purchased $2.00");
        let url = serve(&[json!({"data": {"level": "lite", "limits": [
            {"unit": 6, "number": 1, "percentage": 40}, {"unit": 3, "number": 5, "percentage": 9}]}})]);
        let card = read(zai(&agent(), &url, "made-up", 1));
        assert_eq!(card["windows"][0]["name"], "5 hours");
        assert_eq!(card["windows"][1]["name"], "Week");
        let url = serve(&[json!({"base_resp": {"status_code": 0}, "model_remains": [
            {"current_interval_remaining_percent": 90},
            {"current_interval_total_count": 100, "current_interval_usage_count": 20, "start_time": 0, "end_time": 18_000_000}]})]);
        let card = read(minimax(&agent(), &[&url], "made-up", 1));
        assert_eq!(card["windows"][0]["used"], 80.);
        let url = serve(&[
            json!({"plan_name": "Pro"}),
            json!({"vibe_budget": {"usage_percentage": 61, "payg_enabled": true}}),
        ]);
        let card = read(vibe(&agent(), &url, "made-up", 1));
        assert_eq!(
            (&card["plan"], &card["extra"]),
            (&json!("Pro"), &json!("Pay as you go"))
        );
    }

    #[test]
    fn a_refused_key_says_so_and_a_wait_is_passed_on() {
        let url = fake::serve(vec![(401, "", "{}".to_owned())]);
        assert!(matches!(
            zai(&agent(), &url, "made-up", 1),
            Outcome::Refused(_)
        ));
        let url = fake::serve(vec![(503, "Retry-After: 30\r\n", "{}".to_owned())]);
        assert!(matches!(
            ollama(&agent(), &url, "made-up", 1),
            Outcome::Limited(30)
        ));
    }

    #[test]
    fn cline_and_command_code_come_from_their_own_files() {
        let file = json!({"providers": {"cline": {"settings": {"auth": {"accessToken": "workos:made-up", "accountId": "u1", "expiresAt": 50}}}}});
        assert!(cline_sign_in(&file, 60).is_err());
        let sign_in = cline_sign_in(&file, 10).unwrap().unwrap();
        assert_eq!(sign_in.token, "made-up");
        let url = serve(&[json!({"success": true, "data": {"balance": 2_500_000}})]);
        assert_eq!(
            read(cline(&agent(), &url, &sign_in, Some("Pro"), 1))["extra"],
            "$2.50 left"
        );
        let card = command_code(
            &json!({"accountCache": {"fetchedAt": 4, "result": {"overview": {
                "windowLimits": {"fiveHour": {"used": 1, "cap": 4, "resetAt": 9}},
                "credits": {"monthlyCredits": 7.5}, "subscription": {"planId": "individual-go"}}}}}),
            1,
        )
        .unwrap();
        assert_eq!(card["windows"][0]["used"], 25.);
        assert_eq!(card["plan"], "Individual Go");
    }
}
