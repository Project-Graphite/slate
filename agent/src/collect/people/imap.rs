use super::mime;
use crate::tls::{self, Trust};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);
const LARGEST: usize = 2 * 1024 * 1024;

pub trait Stream: Read + Write {}

impl<T: Read + Write> Stream for T {}

#[derive(Debug, Default, PartialEq)]
pub struct Line {
    pub text: String,
    pub literals: Vec<Vec<u8>>,
}

pub struct Imap {
    stream: BufReader<Box<dyn Stream + Send>>,
    next: u32,
    capabilities: String,
}

fn lost(error: io::Error) -> String {
    format!("The mail server stopped answering: {}", error.kind())
}

pub fn quoted(text: &str) -> Result<String, String> {
    if text.contains(['\r', '\n', '\0']) {
        return Err("A name cannot hold a line break".to_owned());
    }
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

pub fn folder_name(text: &str) -> String {
    let mut out = String::new();
    let mut waiting = Vec::<u16>::new();
    let flush = |waiting: &mut Vec<u16>, out: &mut String| {
        if waiting.is_empty() {
            return;
        }
        let bytes = waiting
            .drain(..)
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<_>>();
        out.push('&');
        out.push_str(
            &crate::apps::base64(&bytes)
                .trim_end_matches('=')
                .replace('/', ","),
        );
        out.push('-');
    };
    for unit in text.encode_utf16() {
        match u8::try_from(unit) {
            Ok(byte @ 0x20..=0x7e) => {
                flush(&mut waiting, &mut out);
                out.push(char::from(byte));
                if byte == b'&' {
                    out.push('-');
                }
            }
            _ => waiting.push(unit),
        }
    }
    flush(&mut waiting, &mut out);
    out
}

fn literal_size(text: &str) -> Option<usize> {
    text.strip_suffix('}')?
        .rsplit_once('{')?
        .1
        .trim_end_matches('+')
        .parse()
        .ok()
}

impl Imap {
    pub fn connect(host: &str, port: u16) -> Result<Self, String> {
        let unreachable =
            |error: io::Error| format!("The mail server was not reached: {}", error.kind());
        let mut plain = tls::dial(host, port, PATIENCE).map_err(unreachable)?;
        if port == 143 {
            let mut reader = BufReader::new(plain.try_clone().map_err(unreachable)?);
            let mut said = String::new();
            reader.read_line(&mut said).map_err(lost)?;
            plain.write_all(b"s STARTTLS\r\n").map_err(lost)?;
            said.clear();
            reader.read_line(&mut said).map_err(lost)?;
            if !said.starts_with("s OK") || !reader.buffer().is_empty() {
                return Err("The mail server offers no encryption on this port".to_owned());
            }
        }
        let (secure, _) = tls::secure(plain, host, Trust::Windows)
            .map_err(|_| "The mail server's certificate is not trusted".to_owned())?;
        let mut imap = Self::over(Box::new(secure));
        if port != 143 {
            imap.line()?;
        }
        Ok(imap)
    }

    pub fn over(stream: Box<dyn Stream + Send>) -> Self {
        Self {
            stream: BufReader::new(stream),
            next: 0,
            capabilities: String::new(),
        }
    }

    fn line(&mut self) -> Result<Line, String> {
        let mut line = Line::default();
        loop {
            let mut raw = Vec::new();
            (&mut self.stream)
                .take(LARGEST as u64)
                .read_until(b'\n', &mut raw)
                .map_err(lost)?;
            if !raw.ends_with(b"\n") {
                return Err("The mail server closed the connection".to_owned());
            }
            line.text
                .push_str(String::from_utf8_lossy(&raw).trim_end_matches(['\r', '\n']));
            let Some(size) = literal_size(&line.text) else {
                return Ok(line);
            };
            if size > LARGEST {
                return Err("That is too large to read here".to_owned());
            }
            let mut literal = vec![0; size];
            self.stream.read_exact(&mut literal).map_err(lost)?;
            line.literals.push(literal);
        }
    }

    pub fn run(&mut self, command: &str) -> Result<Vec<Line>, String> {
        self.next += 1;
        let tag = format!("a{}", self.next);
        self.stream
            .get_mut()
            .write_all(format!("{tag} {command}\r\n").as_bytes())
            .and_then(|()| self.stream.get_mut().flush())
            .map_err(lost)?;
        let mut lines = Vec::new();
        loop {
            let line = self.line()?;
            if let Some(end) = line.text.strip_prefix(&format!("{tag} ")) {
                if end.starts_with("OK") {
                    return Ok(lines);
                }
                return Err(format!(
                    "The mail server refused: {}",
                    end.split_once(' ').map_or(end, |(_, why)| why)
                ));
            }
            lines.push(line);
        }
    }

    pub fn log_in(&mut self, user: &str, password: &str) -> Result<(), String> {
        let found = self.run("CAPABILITY")?;
        self.capabilities = found.into_iter().map(|line| line.text).collect();
        let done = if self.has("AUTH=PLAIN") && self.has("SASL-IR") {
            let sent = format!("\0{user}\0{password}");
            self.run(&format!(
                "AUTHENTICATE PLAIN {}",
                crate::apps::base64(sent.as_bytes())
            ))
        } else {
            self.run(&format!("LOGIN {} {}", quoted(user)?, quoted(password)?))
        };
        done.map_err(|why| {
            let said = why.to_ascii_uppercase();
            if [
                "STOPPED ANSWERING",
                "CLOSED",
                "[UNAVAILABLE]",
                "[LIMIT]",
                "[INUSE]",
                "[SERVERBUG]",
                "SIMULTANEOUS",
            ]
            .iter()
            .any(|passing| said.contains(passing))
            {
                why
            } else {
                "The mail server did not accept the user name or app password".to_owned()
            }
        })?;
        let found = self.run("CAPABILITY")?;
        self.capabilities = found.into_iter().map(|line| line.text).collect();
        Ok(())
    }

    fn has(&self, capability: &str) -> bool {
        self.capabilities
            .split_ascii_whitespace()
            .any(|known| known.eq_ignore_ascii_case(capability))
    }

    pub fn unread(&mut self, folder: &str) -> Result<u64, String> {
        let lines = self.run(&format!(
            "STATUS {} (UNSEEN)",
            quoted(&folder_name(folder))?
        ))?;
        lines
            .iter()
            .filter_map(|line| line.text.rsplit_once("UNSEEN "))
            .find_map(|(_, after)| after.split([' ', ')']).next()?.parse().ok())
            .ok_or_else(|| format!("The mail server told nothing about {folder}"))
    }

    pub fn open(&mut self, folder: &str, changing: bool) -> Result<(), String> {
        let how = if changing { "SELECT" } else { "EXAMINE" };
        self.run(&format!("{how} {}", quoted(&folder_name(folder))?))
            .map(drop)
    }

    pub fn search(&mut self, what: &str) -> Result<Vec<u32>, String> {
        let lines = self.run(&format!("UID SEARCH {what}"))?;
        Ok(lines
            .iter()
            .filter_map(|line| line.text.strip_prefix("* SEARCH"))
            .flat_map(str::split_ascii_whitespace)
            .filter_map(|id| id.parse().ok())
            .collect())
    }

    pub fn headers(&mut self, ids: &[u32]) -> Result<Vec<(u32, String, Vec<u8>)>, String> {
        let set = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        let lines = self.run(&format!(
            "UID FETCH {set} (UID INTERNALDATE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT)])"
        ))?;
        Ok(lines
            .into_iter()
            .filter_map(|mut line| {
                let id = uid(&line.text)?;
                let at = line
                    .text
                    .split_once("INTERNALDATE \"")
                    .and_then(|(_, after)| after.split_once('"'))
                    .map(|(date, _)| date.to_owned())
                    .unwrap_or_default();
                Some((id, at, line.literals.pop()?))
            })
            .collect())
    }

    pub fn whole(&mut self, id: u32) -> Result<mime::Message, String> {
        let lines = self.run(&format!("UID FETCH {id} (UID BODY.PEEK[]<0.400000>)"))?;
        lines
            .into_iter()
            .find_map(|mut line| (uid(&line.text) == Some(id)).then(|| line.literals.pop())?)
            .map(|raw| mime::message(&raw))
            .ok_or_else(|| "That message is no longer there".to_owned())
    }

    fn flags(&mut self, id: u32) -> Result<Option<String>, String> {
        let lines = self.run(&format!("UID FETCH {id} (UID FLAGS)"))?;
        Ok(lines
            .into_iter()
            .find(|line| uid(&line.text) == Some(id))
            .map(|line| line.text))
    }

    pub fn mark_read(&mut self, folder: &str, id: u32) -> Result<(), String> {
        self.open(folder, true)?;
        if self.flags(id)?.is_none() {
            return Err("That message is no longer there".to_owned());
        }
        self.run(&format!("UID STORE {id} +FLAGS.SILENT (\\Seen)"))?;
        self.flags(id)?
            .filter(|flags| flags.contains("\\Seen"))
            .map(drop)
            .ok_or_else(|| "The mail server still shows it unread".to_owned())
    }

    fn special(&mut self, uses: &[&str], names: &[&str]) -> Result<String, String> {
        let lines = self.run("LIST \"\" \"*\"")?;
        let folders = lines.iter().filter_map(listed).collect::<Vec<_>>();
        uses.iter()
            .find_map(|wanted| {
                folders.iter().find(|(flags, _)| {
                    flags
                        .split(' ')
                        .any(|flag| flag.eq_ignore_ascii_case(wanted))
                })
            })
            .or_else(|| {
                names.iter().find_map(|wanted| {
                    folders
                        .iter()
                        .find(|(_, name)| name.eq_ignore_ascii_case(wanted))
                })
            })
            .map(|(_, name)| name.clone())
            .ok_or_else(|| format!("This account has no {} folder", names[0]))
    }

    pub fn put_away(&mut self, folder: &str, id: u32, delete: bool) -> Result<(), String> {
        let target = if delete {
            self.special(
                &["\\Trash"],
                &["Trash", "Deleted Items", "Deleted Messages"],
            )?
        } else {
            self.special(&["\\Archive", "\\All"], &["Archive", "Archives"])?
        };
        self.open(folder, true)?;
        if self.flags(id)?.is_none() {
            return Err("That message is no longer there".to_owned());
        }
        let target = quoted(&target)?;
        if self.has("MOVE") {
            self.run(&format!("UID MOVE {id} {target}"))?;
        } else if self.has("UIDPLUS") {
            self.run(&format!("UID COPY {id} {target}"))?;
            self.run(&format!("UID STORE {id} +FLAGS.SILENT (\\Deleted)"))?;
            self.run(&format!("UID EXPUNGE {id}"))?;
        } else {
            return Err("This mail server cannot move one message safely".to_owned());
        }
        match self.flags(id)? {
            None => Ok(()),
            Some(_) => Err("The message is still in the folder".to_owned()),
        }
    }
}

fn uid(text: &str) -> Option<u32> {
    if !text.contains(" FETCH ") {
        return None;
    }
    text.split_once("UID ")?
        .1
        .split([' ', ')'])
        .next()?
        .parse()
        .ok()
}

fn listed(line: &Line) -> Option<(String, String)> {
    let rest = line.text.strip_prefix("* LIST (")?;
    let (flags, rest) = rest.split_once(") ")?;
    if let Some(name) = line.literals.last() {
        return Some((flags.to_owned(), String::from_utf8_lossy(name).into_owned()));
    }
    let rest = match rest.strip_prefix('"') {
        Some(after) => after.split_once("\" ")?.1,
        None => rest.split_once(' ')?.1,
    };
    let name = rest
        .strip_prefix('"')
        .and_then(|name| name.strip_suffix('"'))
        .map_or_else(
            || rest.to_owned(),
            |name| name.replace("\\\"", "\"").replace("\\\\", "\\"),
        );
    Some((flags.to_owned(), name))
}

#[cfg(test)]
pub mod fake {
    use super::Imap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    pub fn server(
        answer: impl Fn(&str) -> (String, &'static str) + Send + 'static,
    ) -> (Imap, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let heard = Arc::<Mutex<Vec<String>>>::default();
        let seen = heard.clone();
        std::thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            let mut out = socket.try_clone().unwrap();
            for line in BufReader::new(socket).lines() {
                let Ok(line) = line else { break };
                let (tag, command) = line.split_once(' ').unwrap();
                seen.lock().unwrap().push(command.to_owned());
                let (untagged, end) = answer(command);
                out.write_all(format!("{untagged}{tag} {end}\r\n").as_bytes())
                    .unwrap();
            }
        });
        let client = Imap::over(Box::new(TcpStream::connect(address).unwrap()));
        (client, heard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_travel_as_the_server_writes_them() {
        assert_eq!(folder_name("INBOX"), "INBOX");
        assert_eq!(folder_name("A&B"), "A&-B");
        assert_eq!(folder_name("Entwürfe"), "Entw&APw-rfe");
        assert!(quoted("a\r\nb LOGOUT").is_err());
        assert_eq!(quoted("a\"b").unwrap(), "\"a\\\"b\"");
    }

    #[test]
    fn a_busy_server_is_not_taken_for_a_wrong_password() {
        let (mut imap, _heard) = fake::server(|command| {
            let status = if !command.starts_with("LOGIN") {
                "OK done"
            } else if command.contains("wrong") {
                "NO [AUTHENTICATIONFAILED] Invalid credentials"
            } else {
                "NO [UNAVAILABLE] Try later"
            };
            (String::new(), status)
        });
        assert!(
            imap.log_in("u", "right")
                .unwrap_err()
                .ends_with("Try later")
        );
        assert!(
            imap.log_in("u", "wrong")
                .unwrap_err()
                .contains("did not accept")
        );
    }

    #[test]
    fn counting_and_listing_never_open_a_folder_for_writing() {
        let (mut imap, heard) = fake::server(|command| {
            let said = if command.starts_with("STATUS") {
                "* STATUS \"INBOX\" (UNSEEN 3)\r\n".to_owned()
            } else if command.starts_with("UID SEARCH") {
                "* SEARCH 4 9\r\n".to_owned()
            } else if command.starts_with("UID FETCH") {
                let head = "From: A <a@b.c>\r\nSubject: Hi\r\n\r\n";
                format!(
                    "* 1 FETCH (UID 9 INTERNALDATE \"02-Jan-2026 10:00:00 +0100\" BODY[HEADER.FIELDS (FROM SUBJECT)] {{{}}}\r\n{head})\r\n",
                    head.len()
                )
            } else {
                String::new()
            };
            (said, "OK done")
        });
        assert_eq!(imap.unread("INBOX").unwrap(), 3);
        imap.open("INBOX", false).unwrap();
        assert_eq!(imap.search("UNSEEN").unwrap(), [4, 9]);
        let found = imap.headers(&[9]).unwrap();
        assert_eq!(found[0].0, 9);
        assert_eq!(found[0].1, "02-Jan-2026 10:00:00 +0100");
        let heard = heard.lock().unwrap();
        assert!(heard.iter().all(|command| !command.starts_with("SELECT")));
        assert!(
            heard
                .iter()
                .any(|command| command.contains("BODY.PEEK[HEADER"))
        );
    }

    #[test]
    fn a_message_is_moved_only_when_that_cannot_touch_others() {
        let answer = |command: &str| {
            let said = if command.starts_with("LIST") {
                "* LIST (\\HasNoChildren \\Trash) \"/\" \"Bin\"\r\n".to_owned()
            } else if command.starts_with("UID FETCH") {
                "* 1 FETCH (UID 5 FLAGS ())\r\n".to_owned()
            } else {
                String::new()
            };
            (said, "OK done")
        };
        let (mut imap, heard) = fake::server(answer);
        assert!(
            imap.put_away("INBOX", 5, true)
                .unwrap_err()
                .contains("safely")
        );
        assert!(
            heard
                .lock()
                .unwrap()
                .iter()
                .all(|command| !command.contains("EXPUNGE") && !command.contains("STORE"))
        );
        let (mut imap, _) = fake::server(answer);
        assert!(
            imap.mark_read("INBOX", 5)
                .unwrap_err()
                .contains("still shows it unread")
        );
    }
}
