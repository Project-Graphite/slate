use crate::actions::CREATE_NO_WINDOW;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};

const KEPT: usize = 40;
const LINE: usize = 400;

pub type Tail = Arc<Mutex<VecDeque<String>>>;

pub struct Running {
    pub child: Child,
    pub tail: Tail,
    tree: Tree,
    readers: Vec<thread::JoinHandle<()>>,
}

impl Running {
    pub fn start(mut command: Command, folder: &str) -> Result<Self, String> {
        if !folder.is_empty() {
            command.current_dir(folder);
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| error.to_string())?;
        let tree = Tree::of(&child)?;
        let tail = Tail::default();
        let readers = [
            child.stdout.take().map(|out| read(out, tail.clone())),
            child.stderr.take().map(|out| read(out, tail.clone())),
        ]
        .into_iter()
        .flatten()
        .collect();
        Ok(Self {
            child,
            tail,
            tree,
            readers,
        })
    }

    pub fn ended(&mut self) -> Option<ExitStatus> {
        let status = self.child.try_wait().ok().flatten()?;
        if self.readers.iter().all(|reader| reader.is_finished()) {
            return Some(status);
        }
        None
    }

    pub fn kill(&mut self) -> Result<(), String> {
        self.tree.end()?;
        self.child.wait().map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn lines(&self, last: usize) -> Vec<String> {
        let tail = self.tail.lock().unwrap();
        tail.iter()
            .skip(tail.len().saturating_sub(last))
            .cloned()
            .collect()
    }
}

pub struct Tree(isize);

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(HANDLE(self.0 as _)) };
    }
}

impl Tree {
    pub fn end(&self) -> Result<(), String> {
        unsafe { TerminateJobObject(HANDLE(self.0 as _), 1) }.map_err(|error| error.message())
    }

    pub fn of(child: &Child) -> Result<Self, String> {
        let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
            BasicLimitInformation:
                windows::Win32::System::JobObjects::JOBOBJECT_BASIC_LIMIT_INFORMATION {
                    LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    ..Default::default()
                },
            ..Default::default()
        };
        unsafe {
            let job = CreateJobObjectW(None, None).map_err(|error| error.message())?;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
            .and_then(|()| AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())))
            .map_err(|error| error.message())?;
            Ok(Self(job.0 as isize))
        }
    }
}

fn read(from: impl Read + Send + 'static, into: Tail) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(from).split(b'\n') {
            let Ok(line) = line else { return };
            let line = plain(&String::from_utf8_lossy(&line));
            if line.is_empty() {
                continue;
            }
            let mut tail = into.lock().unwrap();
            if tail.len() == KEPT {
                tail.pop_front();
            }
            tail.push_back(line);
        }
    })
}

pub fn plain(line: &str) -> String {
    let mut text = String::new();
    let mut letters = line.trim_end().chars();
    while let Some(letter) = letters.next() {
        if letter == '\u{1b}' {
            if letters.next() == Some('[') {
                letters.find(|end| ('@'..='~').contains(end));
            }
        } else if letter == '\r' {
            text.clear();
        } else if !letter.is_control() || letter == '\t' {
            text.push(letter);
        }
    }
    text.chars().take(LINE).collect()
}

pub fn split(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = None::<String>;
    let mut quoted = false;
    for letter in line.chars() {
        match letter {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            space if space.is_whitespace() && !quoted => words.extend(word.take()),
            letter => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_rewritten_lines_are_cleaned_and_words_split() {
        assert_eq!(plain("\u{1b}[32mok\u{1b}[0m done\r"), "ok done");
        assert_eq!(plain("10%\r100%"), "100%");
        assert_eq!(split(r#"a "b c" """#), ["a", "b c", ""]);
    }
}
