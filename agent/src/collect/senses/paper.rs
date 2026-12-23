use crate::collect::routines::ask;
use crate::collect::{clipboard, looks};
use serde_json::{Value, json};
use std::fs;
use windows::Globalization::Language;
use windows::Graphics::Imaging::BitmapDecoder;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::HSTRING;

const TRACKER: &str = "https://graphite-tracker.project-graphite.com/search?q=";

#[derive(Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub height: f32,
}

fn stamp() -> String {
    let now = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    )
}

fn recognise(picture: &[u8], language: &str) -> windows::core::Result<Vec<Line>> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(picture)?;
    writer.StoreAsync()?.join()?;
    writer.FlushAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let bitmap = BitmapDecoder::CreateAsync(&stream)?
        .join()?
        .GetSoftwareBitmapAsync()?
        .join()?;
    let engine = if language.is_empty() {
        OcrEngine::TryCreateFromUserProfileLanguages()?
    } else {
        OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(language))?)?
    };
    let mut lines = Vec::new();
    for line in engine.RecognizeAsync(&bitmap)?.join()?.Lines()? {
        let mut height = 0.0f32;
        for word in line.Words()? {
            height = height.max(word.BoundingRect()?.Height);
        }
        lines.push(Line {
            text: line.Text()?.to_string(),
            height,
        });
    }
    Ok(lines)
}

pub fn read(picture: &[u8], language: &str) -> Result<Vec<Line>, String> {
    recognise(picture, language)
        .map_err(|error| format!("Windows could not read the picture: {}", error.message()))
}

fn amounts(text: &str) -> Vec<f64> {
    text.split(|letter: char| !(letter.is_ascii_digit() || letter == '.' || letter == ','))
        .filter_map(|word| {
            let word = word.trim_matches(['.', ',']);
            let (whole, cents) = word.rsplit_once(['.', ','])?;
            if cents.len() != 2 {
                return None;
            }
            let whole = whole.replace(['.', ','], "");
            format!("{whole}.{cents}").parse().ok()
        })
        .collect()
}

pub fn total(lines: &[Line]) -> Option<f64> {
    let named = lines.iter().enumerate().rev().find_map(|(at, line)| {
        let text = line.text.to_lowercase();
        let ours =
            text.contains("total") && !text.contains("subtotal") && !text.contains("sub total");
        if !ours {
            return None;
        }
        amounts(&line.text)
            .pop()
            .or_else(|| amounts(&lines.get(at + 1)?.text).pop())
    });
    named.or_else(|| {
        lines
            .iter()
            .flat_map(|line| amounts(&line.text))
            .max_by(f64::total_cmp)
    })
}

pub fn title(lines: &[Line]) -> Option<String> {
    let tallest = lines
        .iter()
        .filter(|line| {
            line.text
                .chars()
                .filter(|letter| letter.is_alphabetic())
                .count()
                > 2
        })
        .max_by(|one, other| one.height.total_cmp(&other.height))?;
    let at = lines.iter().position(|line| line == tallest)?;
    let same = |line: &&Line| line.height > tallest.height * 0.75;
    let mut from = at;
    while from > 0 && same(&&lines[from - 1]) {
        from -= 1;
    }
    Some(
        lines[from..]
            .iter()
            .take_while(same)
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

fn note(name: &str, text: &str) -> Result<Value, String> {
    let id = crate::server::hex(&crate::server::random::<8>().map_err(|error| error.to_string())?);
    ask(&json!({"act": "pad.note.save", "id": id, "name": name, "text": text}))
}

pub fn scan(picture: &[u8], into: &str, language: &str) -> Result<Value, String> {
    let lines = read(picture, language)?;
    let text = lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if text.trim().is_empty() {
        return Err("There is no text to read. Hold it closer and in good light".to_owned());
    }
    match into {
        "note" => {
            note(&format!("Scan {}", stamp()), &text)?;
            Ok("Saved as a note".into())
        }
        "receipt" => {
            let total = total(&lines).ok_or("No amount was found on it")?;
            note(&format!("Receipt {total:.2}, {}", stamp()), &text)?;
            Ok(format!("Saved as a note. The total is {total:.2}").into())
        }
        "title" => {
            let title = title(&lines).ok_or("No title was found on it")?;
            let query = title
                .bytes()
                .map(|byte| {
                    if byte.is_ascii_alphanumeric() {
                        char::from(byte).to_string()
                    } else {
                        format!("%{byte:02X}")
                    }
                })
                .collect::<String>();
            ask(&json!({"act": "link", "url": format!("{TRACKER}{query}")}))?;
            Ok(format!("Looking up “{title}”").into())
        }
        _ => {
            clipboard::copy(&text)?;
            Ok(format!("{} lines are on the PC's clipboard", lines.len()).into())
        }
    }
}

pub fn keep(picture: &[u8], why: &str, series: &str) -> Result<Value, String> {
    let mut folder = looks::pictures()?.join("Slate");
    if !series.is_empty() {
        if !series.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("That time-lapse has no proper name".to_owned());
        }
        folder.push(format!("Time-lapse {series}"));
    }
    fs::create_dir_all(&folder)
        .map_err(|error| format!("The folder for pictures was not made: {error}"))?;
    let why = match why {
        "moved" => " moved",
        "light" => " light",
        _ => "",
    };
    let path = folder.join(format!("{}{why}.jpg", stamp()));
    fs::write(&path, picture).map_err(|error| format!("The picture was not saved: {error}"))?;
    Ok(format!("The picture is in {}", folder.display()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(all: &[(&str, f32)]) -> Vec<Line> {
        all.iter()
            .map(|(text, height)| Line {
                text: (*text).to_owned(),
                height: *height,
            })
            .collect()
    }

    #[test]
    fn the_total_of_a_receipt_is_the_named_one() {
        let receipt = lines(&[
            ("Market 12/23/2026", 20.0),
            ("Subtotal 118.00", 20.0),
            ("VAT 14% 16.52", 20.0),
            ("TOTAL EGP 1,134.52", 24.0),
            ("Cash 1,200.00", 20.0),
        ]);
        assert_eq!(total(&receipt), Some(1_134.52));
        let split = lines(&[("Total", 20.0), ("56,90", 20.0), ("Change 3,10", 20.0)]);
        assert_eq!(total(&split), Some(56.9));
        assert_eq!(
            total(&lines(&[("A 3.50", 1.0), ("B 9.25", 1.0)])),
            Some(9.25)
        );
        assert_eq!(total(&lines(&[("Thank you", 1.0)])), None);
    }

    #[test]
    fn the_title_of_a_cover_is_its_tallest_text() {
        let cover = lines(&[
            ("THE NEW YORK TIMES BESTSELLER", 18.0),
            ("Project Hail", 90.0),
            ("Mary", 84.0),
            ("Andy Weir", 40.0),
        ]);
        assert_eq!(title(&cover).as_deref(), Some("Project Hail Mary"));
        assert_eq!(title(&lines(&[("12", 90.0)])), None);
    }
}
