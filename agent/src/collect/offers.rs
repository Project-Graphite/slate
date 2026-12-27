use super::{personal, program};
use crate::actions::Actions;
use crate::mods::Offer;
use serde_json::{Value, json};
use std::thread;
use std::time::Duration;

const LOOKS: Duration = Duration::from_secs(5);

fn names(offers: &[Offer]) -> String {
    match offers {
        [] => String::new(),
        [one] => one.app.to_owned(),
        [first @ .., last] => format!(
            "{} and {}",
            first
                .iter()
                .map(|one| one.app)
                .collect::<Vec<_>>()
                .join(", "),
            last.app
        ),
    }
}

fn accept(offer: &Offer, strong: bool) -> Value {
    json!({
        "title": if offer.at_the_pc { "Set up on the PC" } else { "Switch on" },
        "press": {"on": offer.id},
        "strong": strong,
    })
}

fn notice(offers: &[Offer]) -> Option<Value> {
    let later = json!({"later": offers.iter().map(|one| one.id).collect::<Vec<_>>()});
    let (about, yes) = match offers {
        [] => return None,
        [one] => (one.about, accept(one, true)),
        _ => (
            "Choose what your devices may show. Nothing is on until you switch it on",
            json!({"title": "Choose", "open": {"offers": true}, "strong": true}),
        ),
    };
    Some(json!({
        "id": format!("offer {later}"),
        "mod": "mods",
        "title": format!("Slate found {}", names(offers)),
        "text": about,
        "icon": "sparkle",
        "quiet": true,
        "away": later,
        "buttons": [yes, {"title": "Not now", "press": later}],
    }))
}

pub fn view(actions: &Actions) -> Value {
    json!({
        "title": "Found by Slate",
        "empty": "Nothing else was found",
        "rows": actions.mods.offers().iter().map(|one| json!({
            "title": one.app,
            "sub": one.about,
            "buttons": [accept(one, false)],
        })).collect::<Vec<_>>(),
    })
}

pub fn publish(actions: &Actions) {
    program::offer(actions.hub(), notice(&actions.mods.offers()));
}

pub fn answer(actions: &Actions, with: &Value) -> Result<Value, String> {
    if let Some(later) = with["later"].as_array() {
        let later = later.iter().filter_map(Value::as_str).collect::<Vec<_>>();
        actions.mods.answered(&later)?;
        publish(actions);
        actions.news();
        return Ok(json!({"close": true}));
    }
    let id = with["on"].as_str().ok_or("Nothing was chosen")?;
    let offers = actions.mods.offers();
    if offers.iter().all(|one| one.id != id) {
        return Err("That was answered already".to_owned());
    }
    Ok(json!({"say": actions.switch_on(id)?, "close": offers.len() == 1}))
}

pub fn run(actions: &Actions) -> ! {
    loop {
        personal::refresh(actions);
        publish(actions);
        thread::sleep(LOOKS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(id: &'static str, app: &'static str, at_the_pc: bool) -> Offer {
        Offer {
            id,
            app,
            about: "What it does",
            at_the_pc,
        }
    }

    #[test]
    fn one_app_is_offered_with_a_switch_and_several_with_a_choice() {
        assert!(notice(&[]).is_none());
        let one = notice(&[offer("steam", "Steam", false)]).unwrap();
        assert_eq!(one["title"], "Slate found Steam");
        assert_eq!(one["text"], "What it does");
        assert_eq!(
            one["buttons"][0],
            json!({"title": "Switch on", "press": {"on": "steam"}, "strong": true})
        );
        assert_eq!(one["away"], json!({"later": ["steam"]}));
        let some = notice(&[
            offer("steam", "Steam", false),
            offer("obs", "OBS", false),
            offer("discord", "Discord", true),
        ])
        .unwrap();
        assert_eq!(some["title"], "Slate found Steam, OBS and Discord");
        assert_eq!(some["buttons"][0]["open"], json!({"offers": true}));
        assert_eq!(
            some["buttons"][1]["press"],
            json!({"later": ["steam", "obs", "discord"]})
        );
        assert_ne!(one["id"], some["id"]);
    }

    #[test]
    fn what_needs_an_account_is_set_up_on_the_pc() {
        assert_eq!(
            accept(&offer("discord", "Discord", true), true)["title"],
            "Set up on the PC"
        );
    }
}
