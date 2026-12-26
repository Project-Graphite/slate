use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::thread::available_parallelism;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows::core::{HSTRING, PCSTR};

const PROCESSOR: u32 = 1;
const MOST_THREADS: usize = 8;
const LANGUAGE: &CStr = c"en";

type Status = i32;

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

struct Calls {
    run: unsafe extern "C" fn(*mut c_void, *const f32, i32, *const Run) -> Status,
    text: unsafe extern "C" fn(*const c_void) -> *const c_char,
    why: unsafe extern "C" fn(Status) -> *const c_char,
    close: unsafe extern "C" fn(*mut c_void),
    unload: unsafe extern "C" fn(*mut c_void),
}

pub struct Engine {
    calls: Calls,
    how: Run,
    model: *mut c_void,
    session: *mut c_void,
}

unsafe impl Send for Engine {}

fn read(text: *const c_char) -> String {
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .trim()
        .to_owned()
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
        let status = unsafe {
            (self.calls.run)(self.session, sound.as_ptr(), sound.len() as i32, &self.how)
        };
        if matches!(status, TRUNCATED | REPEATING) {
            return Ok(String::new());
        }
        self.checked(status)?;
        Ok(read(unsafe { (self.calls.text)(self.session) }))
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
