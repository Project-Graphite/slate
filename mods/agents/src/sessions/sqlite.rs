use serde_json::Value;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;

const READ_ONLY: c_int = 1;
const ROW: c_int = 100;
const DONE: c_int = 101;

#[link(name = "winsqlite3")]
unsafe extern "system" {
    fn sqlite3_open_v2(
        file: *const c_char,
        database: *mut *mut c_void,
        flags: c_int,
        system: *const c_char,
    ) -> c_int;
    fn sqlite3_close(database: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(database: *mut c_void, millis: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        database: *mut c_void,
        sql: *const c_char,
        length: c_int,
        statement: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
    fn sqlite3_column_count(statement: *mut c_void) -> c_int;
    fn sqlite3_column_type(statement: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int64(statement: *mut c_void, column: c_int) -> i64;
    fn sqlite3_column_double(statement: *mut c_void, column: c_int) -> f64;
    fn sqlite3_column_text(statement: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_errmsg(database: *mut c_void) -> *const c_char;
}

struct Database(*mut c_void);

impl Drop for Database {
    fn drop(&mut self) {
        unsafe { sqlite3_close(self.0) };
    }
}

impl Database {
    fn said(&self) -> String {
        unsafe { CStr::from_ptr(sqlite3_errmsg(self.0)) }
            .to_string_lossy()
            .into_owned()
    }
}

pub fn rows(file: &Path, sql: &str) -> Result<Vec<Vec<Value>>, String> {
    let name =
        CString::new(file.to_string_lossy().into_owned()).map_err(|error| error.to_string())?;
    let sql = CString::new(sql).map_err(|error| error.to_string())?;
    let mut database = Database(std::ptr::null_mut());
    let opened =
        unsafe { sqlite3_open_v2(name.as_ptr(), &mut database.0, READ_ONLY, std::ptr::null()) };
    if opened != 0 {
        return Err(database.said());
    }
    let mut statement = std::ptr::null_mut();
    let prepared = unsafe {
        sqlite3_busy_timeout(database.0, 500);
        sqlite3_prepare_v2(
            database.0,
            sql.as_ptr(),
            -1,
            &mut statement,
            std::ptr::null_mut(),
        )
    };
    if prepared != 0 {
        return Err(database.said());
    }
    let mut rows = Vec::new();
    let ended = loop {
        let step = unsafe { sqlite3_step(statement) };
        if step != ROW {
            break step;
        }
        let columns = unsafe { sqlite3_column_count(statement) };
        rows.push(
            (0..columns)
                .map(|column| unsafe { value(statement, column) })
                .collect(),
        );
    };
    let failed = (ended != DONE).then(|| database.said());
    unsafe { sqlite3_finalize(statement) };
    failed.map_or(Ok(rows), Err)
}

unsafe fn value(statement: *mut c_void, column: c_int) -> Value {
    unsafe {
        match sqlite3_column_type(statement, column) {
            1 => sqlite3_column_int64(statement, column).into(),
            2 => sqlite3_column_double(statement, column).into(),
            3 => CStr::from_ptr(sqlite3_column_text(statement, column))
                .to_string_lossy()
                .into_owned()
                .into(),
            _ => Value::Null,
        }
    }
}
