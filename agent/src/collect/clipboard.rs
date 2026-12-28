use crate::apps::base64;
use crate::clipboard::{UNICODE_TEXT, data, opened, unicode};
use crate::config::{Config, Snippet};
use crate::hub::Hub;
use crate::keys;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, IWICImagingFactory, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::System::DataExchange::{
    CountClipboardFormats, EmptyClipboard, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetForegroundWindow, HWND_MESSAGE, WINDOW_EX_STYLE,
    WINDOW_STYLE,
};
use windows::core::{PCWSTR, w};

const DIB: u32 = 8;
const SHOWN: usize = 100_000;
const TYPED: usize = 20_000;
const NAMED: usize = 60;
const LONGEST_SIDE: u32 = 1600;

pub struct Clipboard {
    config: Arc<Config>,
}

#[derive(Default)]
struct Held {
    private: bool,
    text: Option<String>,
    length: usize,
    picture: bool,
    other: bool,
}

impl Clipboard {
    pub fn new(config: Arc<Config>) -> Self {
        Self { config }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        let mut seen = None::<(u32, Vec<Snippet>)>;
        hub.collect("clipboard", Duration::from_millis(700), move || {
            let sequence = unsafe { GetClipboardSequenceNumber() };
            let snippets = self.config.read(|settings| settings.snippets.clone());
            let same = seen.as_ref().is_some_and(|(before, kept)| {
                let named = |one: &Snippet| (one.name.clone(), one.text.clone());
                *before == sequence && kept.iter().map(named).eq(snippets.iter().map(named))
            });
            if same {
                return None;
            }
            let shown = state(sequence, &held()?, &snippets);
            seen = Some((sequence, snippets));
            Some(shown)
        })
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        let field = |key: &str| {
            message[key]
                .as_str()
                .ok_or_else(|| format!("{action} needs {key}"))
        };
        match action {
            "clip.picture" => picture().map(Value::from),
            "clip.copy" => {
                copy(typed(field("text")?)?)?;
                Ok("Copied to the PC".into())
            }
            "clip.paste" => {
                let name = field("name")?;
                let text = self
                    .config
                    .read(|settings| {
                        at(&settings.snippets, name).map(|at| settings.snippets[at].text.clone())
                    })
                    .ok_or_else(|| format!("There is no snippet called {name}"))?;
                if unsafe { GetForegroundWindow() }.is_invalid() {
                    return Err("Select a window on the PC to paste into".to_owned());
                }
                copy(&text)?;
                keys::press("ctrl+v")?;
                Ok(format!("Pasted {name}").into())
            }
            "clip.save" => {
                let text = match message["text"].as_str() {
                    Some(text) => text.to_owned(),
                    None => current()?,
                };
                let name = field("name")?.trim();
                if name.is_empty() || name.chars().count() > NAMED {
                    return Err(format!("Use 1 to {NAMED} characters for the snippet name"));
                }
                typed(&text)?;
                let snippet = Snippet {
                    name: name.to_owned(),
                    text,
                };
                self.config
                    .update(|settings| keep(&mut settings.snippets, snippet))
                    .map_err(|error| format!("The snippet was not saved: {error}"))?;
                Ok(format!("Saved {name}").into())
            }
            "clip.forget" => {
                let name = field("name")?;
                self.config
                    .update(|settings| {
                        if let Some(at) = at(&settings.snippets, name) {
                            settings.snippets.remove(at);
                        }
                    })
                    .map_err(|error| format!("The snippet was not removed: {error}"))?;
                Ok(format!("Removed {name}").into())
            }
            other => Err(format!("unknown clipboard action {other}")),
        }
    }
}

fn state(sequence: u32, held: &Held, snippets: &[Snippet]) -> Value {
    json!({
        "private": held.private,
        "text": held.text,
        "length": held.length,
        "picture": held.picture.then_some(sequence),
        "other": held.other,
        "snippets": snippets
            .iter()
            .map(|snippet| json!({"name": snippet.name, "text": snippet.text}))
            .collect::<Vec<_>>(),
    })
}

fn at(snippets: &[Snippet], name: &str) -> Option<usize> {
    super::named(snippets.iter().map(|snippet| snippet.name.as_str()), name)
}

fn keep(snippets: &mut Vec<Snippet>, snippet: Snippet) {
    match at(snippets, &snippet.name) {
        Some(at) => snippets[at] = snippet,
        None => snippets.push(snippet),
    }
}

fn typed(text: &str) -> Result<&str, String> {
    if text.is_empty() {
        Err("There is no text".to_owned())
    } else if text.chars().count() > TYPED {
        Err(format!("Shorten the text to {TYPED} characters or fewer"))
    } else {
        Ok(text)
    }
}

fn registered(name: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

fn has(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

fn private() -> bool {
    let refused = |name: PCWSTR| {
        let format = registered(name);
        has(format) && data(format).is_none_or(|bytes| says_no(&bytes))
    };
    has(registered(w!(
        "ExcludeClipboardContentFromMonitorProcessing"
    ))) || has(registered(w!("Clipboard Viewer Ignore")))
        || refused(w!("CanIncludeInClipboardHistory"))
        || refused(w!("CanUploadToCloudClipboard"))
}

fn says_no(value: &[u8]) -> bool {
    value
        .first_chunk::<4>()
        .is_none_or(|value| *value == [0; 4])
}

fn held() -> Option<Held> {
    opened(None, || {
        if private() {
            return Held {
                private: true,
                ..Held::default()
            };
        }
        let text = data(UNICODE_TEXT)
            .map(|bytes| unicode(&bytes))
            .filter(|text| !text.is_empty());
        let picture = has(DIB) || has(registered(w!("PNG")));
        Held {
            private: false,
            length: text.as_ref().map_or(0, |text| text.chars().count()),
            other: text.is_none() && !picture && unsafe { CountClipboardFormats() } > 0,
            text: text.map(|text| text.chars().take(SHOWN).collect()),
            picture,
        }
    })
}

fn current() -> Result<String, String> {
    let held = held().ok_or_else(busy)?;
    if held.private {
        return Err("The copied text is private, so Slate does not read it".to_owned());
    }
    if held.length > SHOWN {
        return Err("The copied text is too long to save".to_owned());
    }
    held.text
        .ok_or_else(|| "There is no text on the PC's clipboard".to_owned())
}

fn busy() -> String {
    "Another app is using the clipboard. Try again".to_owned()
}

pub fn copy(text: &str) -> Result<(), String> {
    let letters = text.encode_utf16().chain([0]).collect::<Vec<_>>();
    let failed =
        |error: windows::core::Error| format!("Windows did not copy it: {}", error.message());
    unsafe {
        let owner = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
        .map_err(failed)?;
        let done = opened(Some(owner), || {
            EmptyClipboard().map_err(failed)?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, letters.len() * 2).map_err(failed)?;
            let start = GlobalLock(memory).cast::<u16>();
            if start.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err("Windows did not copy it: no memory".to_owned());
            }
            start.copy_from_nonoverlapping(letters.as_ptr(), letters.len());
            let _ = GlobalUnlock(memory);
            if let Err(error) = SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0))) {
                let _ = GlobalFree(Some(memory));
                return Err(failed(error));
            }
            Ok(())
        });
        let _ = DestroyWindow(owner);
        done.ok_or_else(busy)??;
    }
    let written = opened(None, || data(UNICODE_TEXT)).ok_or_else(busy)?;
    written
        .is_some_and(|bytes| unicode(&bytes) == text)
        .then_some(())
        .ok_or_else(|| "Could not copy the text to the PC’s clipboard. Try again".to_owned())
}

fn picture() -> Result<String, String> {
    let file = opened(None, || {
        if private() {
            return None;
        }
        data(registered(w!("PNG"))).or_else(|| bitmap_file(&data(DIB)?))
    })
    .ok_or_else(busy)?
    .ok_or("There is no picture on the PC's clipboard")?;
    crate::collect::audio::prepare();
    png(&file)
        .map(|bytes| base64(&bytes))
        .map_err(|error| format!("The picture could not be read: {}", error.message()))
}

fn bitmap_file(dib: &[u8]) -> Option<Vec<u8>> {
    let number = |at: usize| Some(u32::from_le_bytes(*dib.get(at..)?.first_chunk()?));
    let header = number(0)?;
    let bits = u16::from_le_bytes(*dib.get(14..)?.first_chunk()?);
    let colours = match number(32)? {
        0 if bits <= 8 => 1 << bits,
        used => used,
    };
    let masks = if header == 40 && number(16)? == 3 {
        12
    } else {
        0
    };
    let pixels = 14u32
        .checked_add(header)?
        .checked_add(masks)?
        .checked_add(colours.checked_mul(4)?)?;
    let length = u32::try_from(dib.len()).ok()?.checked_add(14)?;
    Some(
        [
            b"BM".as_slice(),
            &length.to_le_bytes(),
            &[0; 4],
            &pixels.to_le_bytes(),
            dib,
        ]
        .concat(),
    )
}

fn fitted(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= LONGEST_SIDE {
        return (width, height);
    }
    let shrink =
        |side: u32| (u64::from(side) * u64::from(LONGEST_SIDE) / u64::from(longest)) as u32;
    (shrink(width).max(1), shrink(height).max(1))
}

fn png(file: &[u8]) -> windows::core::Result<Vec<u8>> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
        let input = SHCreateMemStream(Some(file)).ok_or_else(windows::core::Error::from_thread)?;
        let frame = factory
            .CreateDecoderFromStream(&input, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let (width, height) = fitted(width, height);
        let scaled = factory.CreateBitmapScaler()?;
        scaled.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        let stream: IStream =
            SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut page = None;
        encoder.CreateNewFrame(&mut page, std::ptr::null_mut())?;
        let page = page.ok_or_else(windows::core::Error::from_thread)?;
        page.Initialize(None)?;
        page.WriteSource(&scaled, std::ptr::null())?;
        page.Commit()?;
        encoder.Commit()?;
        let mut about = STATSTG::default();
        stream.Stat(&mut about, STATFLAG_NONAME)?;
        let mut bytes = vec![0; about.cbSize as usize];
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut read = 0;
        stream
            .Read(
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                Some(&mut read),
            )
            .ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(name: &str, text: &str) -> Snippet {
        Snippet {
            name: name.to_owned(),
            text: text.to_owned(),
        }
    }

    #[test]
    fn a_snippet_with_the_same_name_is_replaced() {
        let mut snippets = vec![snippet("a", "one")];
        keep(&mut snippets, snippet("b", "two"));
        keep(&mut snippets, snippet("a", "three"));
        assert_eq!(snippets.len(), 2);
        assert_eq!(snippets[0].text, "three");
    }

    #[test]
    fn a_snippet_name_said_in_another_case_is_the_same_snippet() {
        let mut snippets = vec![snippet("Address", "one")];
        keep(&mut snippets, snippet("address", "two"));
        assert_eq!(snippets.len(), 1);
        assert_eq!(snippets[0].text, "two");
        let mut both = vec![snippet("work", "one"), snippet("Work", "two")];
        keep(&mut both, snippet("Work", "three"));
        assert_eq!((&*both[0].text, &*both[1].text), ("one", "three"));
    }

    #[test]
    fn empty_and_oversized_text_is_refused() {
        assert!(typed("").is_err());
        assert!(typed(&"a".repeat(TYPED + 1)).is_err());
        assert_eq!(typed("fine"), Ok("fine"));
    }

    #[test]
    fn a_zero_means_do_not_keep_this() {
        assert!(says_no(&[0, 0, 0, 0]));
        assert!(says_no(&[]));
        assert!(!says_no(&[1, 0, 0, 0]));
    }

    #[test]
    fn the_picture_id_follows_the_clipboard_and_private_copies_show_nothing() {
        let held = Held {
            picture: true,
            ..Held::default()
        };
        assert_eq!(state(7, &held, &[])["picture"], 7);
        let hidden = Held {
            private: true,
            ..Held::default()
        };
        let shown = state(8, &hidden, &[snippet("a", "one")]);
        assert_eq!(shown["private"], true);
        assert!(shown["text"].is_null() && shown["picture"].is_null());
        assert_eq!(shown["snippets"][0]["name"], "a");
    }

    #[test]
    fn utf16_stops_at_its_end_mark() {
        assert_eq!(unicode(&[b'h', 0, b'i', 0, 0, 0, b'x', 0]), "hi");
    }

    #[test]
    fn a_copied_bitmap_becomes_a_png() {
        let mut dib = [40u32, 2, 2].map(u32::to_le_bytes).concat();
        dib.extend([1, 0, 32, 0]);
        dib.extend([0; 24]);
        dib.extend([200; 16]);
        let file = bitmap_file(&dib).unwrap();
        assert_eq!(file[10..14], 54u32.to_le_bytes());
        crate::collect::audio::prepare();
        assert!(base64(&png(&file).unwrap()).starts_with("iVBOR"));
        assert!(bitmap_file(&dib[..20]).is_none());
    }

    #[test]
    fn big_pictures_are_shrunk_and_keep_their_shape() {
        assert_eq!(fitted(3840, 2160), (1600, 900));
        assert_eq!(fitted(800, 600), (800, 600));
        assert_eq!(fitted(100_000, 2), (1600, 1));
    }

    #[test]
    #[ignore = "reads this PC's clipboard"]
    fn show_what_kind_of_thing_is_copied() {
        let held = held().unwrap();
        println!(
            "private {} text {} length {} picture {} other {}",
            held.private,
            held.text.is_some(),
            held.length,
            held.picture,
            held.other
        );
        if held.picture {
            println!("png of {} letters in base64", picture().unwrap().len());
        }
    }
}
