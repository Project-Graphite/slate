use windows::Win32::Globalization::MultiByteToWideChar;

pub fn base64(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut held, mut bits) = (0u32, 0);
    for byte in text {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' | b',' => 63,
            b'=' => break,
            _ => continue,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    out
}

fn quoted(text: &[u8], in_header: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let byte = text[at];
        at += 1;
        if byte == b'_' && in_header {
            out.push(b' ');
        } else if byte != b'=' {
            out.push(byte);
        } else if text[at..].starts_with(b"\r\n") {
            at += 2;
        } else if text[at..].starts_with(b"\n") {
            at += 1;
        } else if let Some(value) = text
            .get(at..at + 2)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        {
            out.push(value);
            at += 2;
        } else {
            out.push(byte);
        }
    }
    out
}

fn code_page(charset: &str) -> Option<u32> {
    let name = charset.to_ascii_lowercase();
    let number = |prefix: &str| name.strip_prefix(prefix)?.parse::<u32>().ok();
    number("windows-")
        .or_else(|| number("cp"))
        .or_else(|| number("iso-8859-").map(|part| 28590 + part))
        .or(match name.as_str() {
            "koi8-r" => Some(20866),
            "koi8-u" => Some(21866),
            "shift_jis" | "shift-jis" => Some(932),
            "gb2312" | "gbk" => Some(936),
            "gb18030" => Some(54936),
            "big5" => Some(950),
            "euc-kr" | "ks_c_5601-1987" => Some(949),
            "euc-jp" => Some(51932),
            "iso-2022-jp" => Some(50220),
            _ => None,
        })
}

pub fn text(bytes: &[u8], charset: &str) -> String {
    let Some(page) = code_page(charset) else {
        return String::from_utf8_lossy(bytes).into_owned();
    };
    if bytes.is_empty() {
        return String::new();
    }
    let flags = Default::default();
    let needed = unsafe { MultiByteToWideChar(page, flags, bytes, None) };
    if needed <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut wide = vec![0; needed as usize];
    let written = unsafe { MultiByteToWideChar(page, flags, bytes, Some(&mut wide)) };
    String::from_utf16_lossy(&wide[..written.max(0) as usize])
}

fn word(token: &str) -> Option<(String, usize)> {
    let inner = token.strip_prefix("=?")?;
    let (charset, rest) = inner.split_once('?')?;
    let (kind, rest) = rest.split_once('?')?;
    let (data, _) = rest.split_once("?=")?;
    let bytes = match kind {
        "B" | "b" => base64(data.as_bytes()),
        "Q" | "q" => quoted(data.as_bytes(), true),
        _ => return None,
    };
    let used = 2 + charset.len() + 1 + kind.len() + 1 + data.len() + 2;
    let charset = charset.split('*').next().unwrap_or(charset);
    Some((text(&bytes, charset), used))
}

pub fn header(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    let mut after_word = false;
    while let Some(at) = rest.find("=?") {
        let Some((decoded, used)) = word(&rest[at..]) else {
            out.push_str(&rest[..at + 2]);
            rest = &rest[at + 2..];
            after_word = false;
            continue;
        };
        let between = &rest[..at];
        if !(after_word && between.trim().is_empty()) {
            out.push_str(between);
        }
        out.push_str(&decoded);
        rest = &rest[at + used..];
        after_word = true;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn fields(head: &str) -> Vec<(String, String)> {
    let mut fields = Vec::<(String, String)>::new();
    for line in head.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some((_, value)) = fields.last_mut() {
                value.push_str(line);
            }
        } else if let Some((name, value)) = line.split_once(':') {
            fields.push((name.to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    fields
}

pub fn field<'a>(fields: &'a [(String, String)], name: &str) -> &'a str {
    fields
        .iter()
        .find(|(known, _)| known == name)
        .map_or("", |(_, value)| value)
}

pub fn sender(from: &str) -> String {
    let decoded = header(from);
    let name = decoded
        .split('<')
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches('"');
    if name.is_empty() {
        decoded.trim_matches(['<', '>', ' ']).to_owned()
    } else {
        name.to_owned()
    }
}

fn parameter(value: &str, name: &str) -> Option<String> {
    value.split(';').skip(1).find_map(|part| {
        let (key, value) = part.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then(|| value.trim().trim_matches('"').to_owned())
    })
}

fn split(raw: &[u8]) -> (String, &[u8]) {
    let end = |pattern: &[u8]| {
        raw.windows(pattern.len())
            .position(|window| window == pattern)
            .map(|at| (at, at + pattern.len()))
    };
    let (head, body) = [end(b"\r\n\r\n"), end(b"\n\n")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or((raw.len(), raw.len()));
    (
        String::from_utf8_lossy(&raw[..head]).into_owned(),
        &raw[body..],
    )
}

#[derive(Default)]
struct Parts {
    plain: Option<String>,
    html: Option<String>,
    files: Vec<String>,
}

fn walk(raw: &[u8], depth: u8, found: &mut Parts) {
    let (head, body) = split(raw);
    let fields = fields(&head);
    let kind = field(&fields, "content-type");
    let essence = kind
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let disposition = field(&fields, "content-disposition");
    if essence.starts_with("multipart/") && depth < 8 {
        let Some(boundary) = parameter(kind, "boundary") else {
            return;
        };
        let mark = format!("--{boundary}").into_bytes();
        let mut starts = body
            .windows(mark.len())
            .enumerate()
            .filter(|(at, window)| *window == mark && (*at == 0 || body[at - 1] == b'\n'))
            .map(|(at, _)| at)
            .peekable();
        while let Some(at) = starts.next() {
            let from = at + mark.len();
            if body[from..].starts_with(b"--") {
                break;
            }
            let to = starts.peek().copied().unwrap_or(body.len());
            let part = &body[from..to];
            let part = part
                .strip_prefix(b"\r\n")
                .or_else(|| part.strip_prefix(b"\n"))
                .unwrap_or(part);
            walk(part, depth + 1, found);
        }
        return;
    }
    let attached = disposition.to_ascii_lowercase().starts_with("attachment");
    if attached || !(essence.is_empty() || essence.starts_with("text/")) {
        if let Some(name) = parameter(disposition, "filename").or_else(|| parameter(kind, "name")) {
            found.files.push(header(&name));
        }
        return;
    }
    let bytes = match field(&fields, "content-transfer-encoding")
        .to_ascii_lowercase()
        .as_str()
    {
        "base64" => base64(body),
        "quoted-printable" => quoted(body, false),
        _ => body.to_vec(),
    };
    let words = text(&bytes, &parameter(kind, "charset").unwrap_or_default());
    if essence == "text/html" {
        found.html.get_or_insert(words);
    } else {
        found.plain.get_or_insert(words);
    }
}

pub fn stripped(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let lower = rest
            .chars()
            .take(8)
            .collect::<String>()
            .to_ascii_lowercase();
        let hidden = ["style", "script", "head"]
            .into_iter()
            .find(|name| lower[1..].starts_with(name) && !lower[1..].starts_with("header"));
        let close = match hidden {
            Some(name) => {
                let end = format!("</{name}>");
                rest.to_ascii_lowercase()
                    .find(&end)
                    .map(|found| found + end.len())
            }
            None => rest.find('>').map(|found| found + 1),
        };
        if ["<br", "</p", "</div", "</li", "</tr", "</h"]
            .iter()
            .any(|tag| lower.starts_with(tag))
        {
            out.push('\n');
        }
        rest = &rest[close.unwrap_or(rest.len())..];
    }
    out.push_str(rest);
    let out = entities(&out);
    let mut lines = Vec::<&str>::new();
    for line in out.lines().map(str::trim) {
        if !line.is_empty() || lines.last().is_some_and(|last| !last.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_owned()
}

fn entities(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let number = name
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    name.strip_prefix('#')
                        .and_then(|digits| digits.parse().ok())
                });
            let letter = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                "zwnj" | "shy" => Some('\u{ad}'),
                _ => number.and_then(char::from_u32),
            };
            letter.map(|letter| (letter, end + 1))
        });
        match found {
            Some((letter, used)) => {
                if letter != '\u{ad}' {
                    out.push(letter);
                }
                rest = &rest[used..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub struct Message {
    pub fields: Vec<(String, String)>,
    pub text: String,
    pub files: Vec<String>,
}

pub fn message(raw: &[u8]) -> Message {
    let mut found = Parts::default();
    walk(raw, 0, &mut found);
    let text = found
        .plain
        .filter(|words| !words.trim().is_empty())
        .map(|words| words.replace("\r\n", "\n").trim().to_owned())
        .or_else(|| found.html.as_deref().map(stripped))
        .unwrap_or_default();
    Message {
        fields: fields(&split(raw).0),
        text,
        files: found.files,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_are_decoded_across_encodings_and_folds() {
        assert_eq!(
            header("=?utf-8?B?SGVsbG8g?= =?utf-8?Q?w=C3=B6rld?= again"),
            "Hello wörld again"
        );
        assert_eq!(header("=?iso-8859-1?q?caf=E9_au_lait?="), "café au lait");
        assert_eq!(header("=?windows-1256?B?48fI?="), "ماب");
        assert_eq!(header("plain =? not a word"), "plain =? not a word");
        assert_eq!(header("=?utf-8*en?Q?=C3=A9?= é"), "é é");
        assert_eq!(sender("\"Ann Lee\" <ann@example.com>"), "Ann Lee");
        assert_eq!(sender("<bob@example.com>"), "bob@example.com");
    }

    #[test]
    fn the_plain_part_wins_and_attachments_are_only_named() {
        let raw = b"Subject: =?utf-8?Q?Two_parts?=\r\nContent-Type: multipart/mixed; boundary=\"a\"\r\n\r\n--a\r\nContent-Type: multipart/alternative; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nOne =\r\nline, =C3=A9\r\n--b\r\nContent-Type: text/html\r\n\r\n<p>no</p>\r\n--b--\r\n--a\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"a.pdf\"\r\n\r\nJVBE\r\n--a--\r\n";
        let found = message(raw);
        assert_eq!(found.text, "One line, é");
        assert_eq!(found.files, ["a.pdf"]);
        assert_eq!(header(field(&found.fields, "subject")), "Two parts");
    }

    #[test]
    fn html_alone_becomes_readable_text() {
        let raw = b"Content-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\nPGhlYWQ+PHRpdGxlPng8L3RpdGxlPjwvaGVhZD48c3R5bGU+cHt9PC9zdHlsZT48cD5UZWEgJmFtcDsgY2FrZTwvcD48cD4mIzgzNjQ7NTwvcD4=";
        assert_eq!(message(raw).text, "Tea & cake\n€5");
    }
}
