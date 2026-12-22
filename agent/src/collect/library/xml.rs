use std::collections::HashMap;

pub struct Element {
    pub attributes: HashMap<String, String>,
    pub text: String,
    pub inside: String,
}

pub fn elements(xml: &str, name: &str) -> Vec<Element> {
    let mut found = Vec::new();
    for (at, _) in xml.match_indices('<') {
        let tag = &xml[at + 1..];
        let end = tag
            .find(|letter: char| letter.is_whitespace() || letter == '>' || letter == '/')
            .unwrap_or(tag.len());
        let full = &tag[..end];
        if full.rsplit(':').next() != Some(name) || full.starts_with(['?', '!']) {
            continue;
        }
        let Some(close) = tag.find('>') else {
            continue;
        };
        let after = &tag[close + 1..];
        let inside = if tag[..close].ends_with('/') {
            ""
        } else {
            &after[..after.find(&format!("</{full}>")).unwrap_or(0)]
        };
        found.push(Element {
            attributes: attributes(&tag[end..close]),
            text: plain(inside.split('<').next().unwrap_or_default().trim()),
            inside: inside.to_owned(),
        });
    }
    found
}

fn attributes(mut rest: &str) -> HashMap<String, String> {
    let mut found = HashMap::new();
    while let Some((name, value)) = rest.split_once('=') {
        let value = value.trim_start();
        let Some(quote) = value
            .chars()
            .next()
            .filter(|quote| ['"', '\''].contains(quote))
        else {
            break;
        };
        let Some((value, after)) = value[1..].split_once(quote) else {
            break;
        };
        found.insert(name.trim().to_owned(), plain(value));
        rest = after;
    }
    found
}

fn plain(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

pub fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_are_found_by_their_local_name() {
        let xml = r#"<?xml version="1.0"?><s:Body><trt:Profiles token="a&amp;b"><tt:XAddr>http://cam/ptz</tt:XAddr></trt:Profiles><Timeline type="music" volume="40"/></s:Body>"#;
        assert_eq!(elements(xml, "Profiles")[0].attributes["token"], "a&b");
        assert_eq!(elements(xml, "XAddr")[0].text, "http://cam/ptz");
        assert_eq!(elements(xml, "Timeline")[0].attributes["volume"], "40");
        assert!(elements(xml, "Missing").is_empty());
    }
}
