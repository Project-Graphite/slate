use crate::collect::pad;
use crate::config::Config;
use graphite_notifications::{self as notifications, Card, Event, Settings};
use std::io;

pub use graphite_notifications::Tone;

pub fn start(config: &Config, moved: impl Fn() + Send + Sync + 'static) {
    if let Err(error) = share(config) {
        crate::log::write(&format!("the place of messages was not kept: {error}"));
    }
    notifications::start("Slate", move |event| match event {
        Event::Moved => moved(),
        Event::Failed { why } => crate::log::write(&format!("message on the screen: {why}")),
        _ => {}
    });
}

fn share(config: &Config) -> io::Result<()> {
    let Some(own) = config.read(|settings| settings.overlay.clone()) else {
        return Ok(());
    };
    if !Settings::saved() {
        own.save()?;
    }
    config.update(|settings| settings.overlay = None)
}

pub fn tell(tone: Tone, text: &str) {
    notifications::show(card(tone, text));
}

pub fn tell_later(tone: Tone, text: &str) {
    if !pad::waits(text) {
        tell(tone, text);
    }
}

fn card(tone: Tone, text: &str) -> Card {
    let (title, text) = text.trim().split_once('\n').unwrap_or((text.trim(), ""));
    Card {
        tone,
        title: title.to_owned(),
        text: text.to_owned(),
        ..Card::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphite_notifications::Place;
    use std::path::PathBuf;

    #[test]
    fn the_first_line_is_the_heading_and_the_rest_is_the_text() {
        let mail = card(
            Tone::News,
            " Mail\nAnna: see you at eight\nBring the notes ",
        );
        assert_eq!(
            (&*mail.title, &*mail.text),
            ("Mail", "Anna: see you at eight\nBring the notes")
        );
        let saved = card(Tone::Done, "Recording saved");
        assert_eq!((&*saved.title, &*saved.text), ("Recording saved", ""));
    }

    #[test]
    fn the_place_chosen_in_an_older_slate_goes_to_the_one_all_apps_share_only_once() {
        let shared = PathBuf::from(std::env::var_os("GRAPHITE_DATA").unwrap());
        let _ = std::fs::remove_file(shared.join("notifications.json"));
        let folder = std::env::temp_dir().join(format!("slate-place-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let older = r#"{"overlay":{"place":"top-end","across":16.0,"down":73.0,"screen":"","seconds":2,"games":true}}"#;
        std::fs::write(folder.join("config.json"), older).unwrap();
        let config = Config::at(folder.clone()).unwrap();
        share(&config).unwrap();
        let shared = Settings::load();
        assert_eq!(
            (shared.place, shared.down, shared.seconds),
            (Place::TopEnd, 73.0, 2)
        );
        assert!(config.read(|settings| settings.overlay.is_none()));
        let kept = std::fs::read_to_string(folder.join("config.json")).unwrap();
        assert!(!kept.contains("overlay"), "{kept}");
        Settings::change(|settings| settings.seconds = 8).unwrap();
        std::fs::write(folder.join("config.json"), older).unwrap();
        share(&Config::at(folder.clone()).unwrap()).unwrap();
        assert_eq!(Settings::load().seconds, 8);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
