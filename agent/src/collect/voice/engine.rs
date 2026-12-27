use super::gate::RATE;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::available_parallelism;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows::core::{HSTRING, PCSTR};

const PROCESSOR: u32 = 1;
const MOST_THREADS: usize = 8;
const LANGUAGE: &CStr = c"en";
const FIRST_TOKENS: usize = 32;
const TOKENS_A_SECOND: usize = 12;
const DIVISIBLE: usize = RATE * 3;
const LULL: usize = RATE / 10;
const COPIES: usize = 3;

type Status = i32;

const ABORTED: Status = 13;
const TRUNCATED: Status = 18;
const REPEATING: Status = 19;

#[repr(C)]
#[derive(Clone, Copy)]
struct Backends {
    size: u64,
    folder: *const c_char,
    allowed: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Session {
    size: u64,
    threads: i32,
    cache: i32,
    context: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Run {
    size: u64,
    task: i32,
    timestamps: i32,
    punctuation: i32,
    numbers: i32,
    speakers: i32,
    language: *const c_char,
    translated: *const c_char,
    tags: bool,
    family: *const c_void,
    drafts: i32,
    vocabulary: *const *const c_char,
    terms: i32,
    prompt: *const c_char,
    prefix: *const c_char,
    style: i32,
}

type Spent = unsafe extern "C" fn(*mut c_void) -> bool;

struct Calls {
    run: unsafe extern "C" fn(*mut c_void, *const f32, i32, *const Run) -> Status,
    text: unsafe extern "C" fn(*const c_void) -> *const c_char,
    why: unsafe extern "C" fn(Status) -> *const c_char,
    limit: unsafe extern "C" fn(*mut c_void, Spent, *mut c_void),
    close: unsafe extern "C" fn(*mut c_void),
    unload: unsafe extern "C" fn(*mut c_void),
}

pub struct Engine {
    calls: Calls,
    how: Run,
    model: *mut c_void,
    session: *mut c_void,
    tokens: Box<AtomicUsize>,
}

unsafe impl Send for Engine {}

fn read(text: *const c_char) -> String {
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .trim()
        .to_owned()
}

unsafe extern "C" fn spent(tokens: *mut c_void) -> bool {
    unsafe { &*tokens.cast::<AtomicUsize>() }
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
            left.checked_sub(1)
        })
        .is_err()
}

fn lull(sound: &[f32]) -> usize {
    let loud = |from: &usize| {
        sound[*from..from + LULL]
            .iter()
            .map(|sample| sample * sample)
            .sum::<f32>()
    };
    (sound.len() / 4..sound.len() * 3 / 4)
        .step_by(LULL)
        .min_by(|one, other| loud(one).total_cmp(&loud(other)))
        .map_or(sound.len() / 2, |from| from + LULL / 2)
}

fn unlooped(text: &str) -> String {
    let mut words = text.split_whitespace().collect::<Vec<_>>();
    words.pop();
    let same = |one: &str, other: &str| {
        let letters = |word: &str| {
            word.chars()
                .filter(|letter| letter.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        };
        letters(one) == letters(other)
    };
    let looped = (1..=words.len() / COPIES).find_map(|step| {
        let copied = (step..words.len())
            .rev()
            .take_while(|at| same(words[*at], words[at - step]))
            .count();
        (copied >= step * (COPIES - 1)).then(|| words.len() - copied)
    });
    words.truncate(looped.unwrap_or(words.len()));
    words.join(" ")
}

fn plain(path: &Path) -> Result<CString, String> {
    path.to_str()
        .and_then(|path| CString::new(path).ok())
        .ok_or_else(|| "The folder of the speech engine cannot be read".to_owned())
}

impl Engine {
    pub fn load(library: &Path, model: &Path) -> Result<Self, String> {
        let folder = plain(library.parent().unwrap_or(library))?;
        let model = plain(model)?;
        let handle =
            unsafe { LoadLibraryExW(&HSTRING::from(library), None, LOAD_WITH_ALTERED_SEARCH_PATH) }
                .map_err(|error| format!("The speech engine did not start: {}", error.message()))?;
        macro_rules! take {
            ($name:literal) => {
                unsafe {
                    std::mem::transmute_copy(
                        &GetProcAddress(handle, PCSTR(concat!($name, "\0").as_ptr()))
                            .ok_or(concat!("The speech engine lacks ", $name))?,
                    )
                }
            };
        }
        macro_rules! usual {
            ($name:literal, $of:ty) => {{
                let fill: unsafe extern "C" fn(*mut $of) = take!($name);
                unsafe {
                    let mut usual = std::mem::zeroed::<$of>();
                    fill(&mut usual);
                    usual
                }
            }};
        }
        let quiet: unsafe extern "C" fn(*const c_void, *mut c_void) = take!("transcribe_log_set");
        let begin: unsafe extern "C" fn(*const Backends) -> Status =
            take!("transcribe_init_backends_ex");
        let open: unsafe extern "C" fn(*const c_char, *const c_void, *mut *mut c_void) -> Status =
            take!("transcribe_model_load_file");
        let start: unsafe extern "C" fn(*mut c_void, *const Session, *mut *mut c_void) -> Status =
            take!("transcribe_session_init");
        let mut engine = Self {
            calls: Calls {
                run: take!("transcribe_run"),
                text: take!("transcribe_full_text"),
                why: take!("transcribe_status_string"),
                limit: take!("transcribe_set_abort_callback"),
                close: take!("transcribe_session_free"),
                unload: take!("transcribe_model_free"),
            },
            how: Run {
                timestamps: 0,
                language: LANGUAGE.as_ptr(),
                ..usual!("transcribe_run_params_init", Run)
            },
            model: null_mut(),
            session: null_mut(),
            tokens: Box::default(),
        };
        let backends = Backends {
            folder: folder.as_ptr(),
            allowed: PROCESSOR,
            ..usual!("transcribe_backend_init_params_init", Backends)
        };
        let session = Session {
            threads: available_parallelism()
                .map_or(2, |all| (all.get() / 2).clamp(1, MOST_THREADS) as i32),
            ..usual!("transcribe_session_params_init", Session)
        };
        unsafe {
            quiet(null(), null_mut());
            engine.checked(begin(&backends))?;
            let opened = open(model.as_ptr(), null(), &mut engine.model);
            engine.checked(opened)?;
            let started = start(engine.model, &session, &mut engine.session);
            engine.checked(started)?;
            let tokens = (&raw const *engine.tokens).cast_mut().cast();
            (engine.calls.limit)(engine.session, spent, tokens);
        }
        Ok(engine)
    }

    fn checked(&self, status: Status) -> Result<(), String> {
        if status == 0 {
            return Ok(());
        }
        let why = read(unsafe { (self.calls.why)(status) });
        Err(format!("The speech engine failed: {why}"))
    }

    pub fn hear(&mut self, sound: &[f32]) -> Result<String, String> {
        self.tokens.store(
            FIRST_TOKENS + sound.len() * TOKENS_A_SECOND / RATE,
            Ordering::Relaxed,
        );
        let status = unsafe {
            (self.calls.run)(self.session, sound.as_ptr(), sound.len() as i32, &self.how)
        };
        let endless = matches!(status, ABORTED | TRUNCATED | REPEATING);
        if endless && sound.len() >= DIVISIBLE {
            let (first, rest) = sound.split_at(lull(sound));
            let halves = [self.hear(first)?, self.hear(rest)?];
            return Ok(halves.join(" ").trim().to_owned());
        }
        if !endless {
            self.checked(status)?;
        }
        let text = read(unsafe { (self.calls.text)(self.session) });
        Ok(if endless { unlooped(&text) } else { text })
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            (self.calls.close)(self.session);
            (self.calls.unload)(self.model);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_that_never_ends_is_written_once() {
        let looped = |said: &str, again: &str| unlooped(&format!("{said}{}", again.repeat(40)));
        assert_eq!(
            looped("See you on Tuesday. ", "Ha ha "),
            "See you on Tuesday. Ha"
        );
        assert_eq!(looped("He said ", "no, "), "He said no,");
        assert_eq!(looped("Then ", "I know, "), "Then I know,");
        assert_eq!(looped("", "va"), "");
        assert_eq!(
            unlooped("Nothing is said twice here"),
            "Nothing is said twice"
        );
    }

    #[test]
    fn a_sound_is_parted_where_it_is_quiet() {
        let mut sound = vec![0.2; RATE * 4];
        sound[RATE * 2 + 800..RATE * 2 + 4_800].fill(0.001);
        assert!((RATE * 2 + 800..RATE * 2 + 4_800).contains(&lull(&sound)));
    }
}
