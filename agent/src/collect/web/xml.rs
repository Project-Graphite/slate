const DEPTH: usize = 64;
const ELEMENTS: usize = 100_000;

#[derive(Debug, Default)]
pub struct Element {
    pub prefix: String,
    pub name: String,
    attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug)]
pub enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|child| match child {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    pub fn child(&self, prefix: &str, name: &str) -> Option<&Element> {
        self.elements()
            .find(|element| element.prefix == prefix && element.name == name)
    }

    pub fn all<'a>(&'a self, name: &'a str, found: &mut Vec<&'a Element>) {
        for element in self.elements() {
            if element.name == name {
                found.push(element);
            } else {
                element.all(name, found);
            }
        }
    }

    pub fn text(&self) -> String {
        self.children
            .iter()
            .map(|child| match child {
                Node::Element(element) => element.text(),
                Node::Text(text) => text.clone(),
            })
            .collect()
    }

    pub fn markup(&self) -> String {
        self.children
            .iter()
            .map(|child| match child {
                Node::Element(element) => {
                    let source = element
                        .attribute("src")
                        .map(|source| format!(" src=\"{}\"", source.replace('"', "%22")))
                        .unwrap_or_default();
                    format!("<{0}{source}>{1}</{0}>", element.name, element.markup())
                }
                Node::Text(text) => text
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;"),
            })
            .collect()
    }
}

pub fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    })
}

pub fn unescape(text: &str, named: fn(&str) -> Option<char>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = rest
            .find(';')
            .filter(|end| *end <= 12)
            .and_then(|end| Some((named(&rest[1..end])?, end)));
        match found {
            Some((letter, end)) => {
                out.push(letter);
                rest = &rest[end + 1..];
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

fn broken() -> String {
    "That is not well formed XML".to_owned()
}

fn after<'a>(text: &'a str, end: &str) -> Result<(&'a str, &'a str), String> {
    text.split_once(end).ok_or_else(broken)
}

fn declaration(text: &str) -> Result<&str, String> {
    let mut depth = 0;
    let mut quote = None;
    for (at, letter) in text.char_indices() {
        match (quote, letter) {
            (Some(open), _) if letter == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(letter),
            (None, '[') => depth += 1,
            (None, ']') => depth -= 1,
            (None, '>') if depth <= 0 => return Ok(&text[at + 1..]),
            _ => {}
        }
    }
    Err(broken())
}

fn split_name(name: &str) -> (String, String) {
    let (prefix, local) = name.split_once(':').unwrap_or(("", name));
    (prefix.to_owned(), local.to_owned())
}

fn open(tag: &str) -> Result<(Element, bool), String> {
    let (tag, closed) = tag
        .strip_suffix('/')
        .map_or((tag, false), |tag| (tag, true));
    let end = tag.find(char::is_whitespace).unwrap_or(tag.len());
    if end == 0 {
        return Err(broken());
    }
    let (prefix, name) = split_name(&tag[..end]);
    let mut element = Element {
        prefix,
        name,
        ..Element::default()
    };
    let mut rest = tag[end..].trim_start();
    while !rest.is_empty() {
        let (name, value) = after(rest, "=")?;
        let value = value.trim_start();
        let quote = value
            .chars()
            .next()
            .filter(|quote| matches!(quote, '"' | '\''))
            .ok_or_else(broken)?;
        let (value, left) = after(&value[1..], if quote == '"' { "\"" } else { "'" })?;
        element
            .attributes
            .push((name.trim().to_owned(), unescape(value, entity)));
        rest = left.trim_start();
    }
    Ok((element, closed))
}

fn tag_end(text: &str) -> Result<usize, String> {
    let mut quote = None;
    for (at, letter) in text.char_indices() {
        match quote {
            Some(open) if letter == open => quote = None,
            Some(_) => {}
            None if matches!(letter, '"' | '\'') => quote = Some(letter),
            None if letter == '>' => return Ok(at),
            None if letter == '<' => break,
            None => {}
        }
    }
    Err(broken())
}

pub fn parse(text: &str) -> Result<Element, String> {
    let mut stack = vec![Element::default()];
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    let mut count = 0;
    while !rest.is_empty() {
        let top = stack.len() - 1;
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = after(comment, "-->")?.1;
        } else if let Some(data) = rest.strip_prefix("<![CDATA[") {
            let (data, left) = after(data, "]]>")?;
            stack[top].children.push(Node::Text(data.to_owned()));
            rest = left;
        } else if let Some(instruction) = rest.strip_prefix("<?") {
            rest = after(instruction, "?>")?.1;
        } else if let Some(skipped) = rest.strip_prefix("<!") {
            rest = declaration(skipped)?;
        } else if let Some(closing) = rest.strip_prefix("</") {
            let (name, left) = after(closing, ">")?;
            let element = stack.pop().ok_or_else(broken)?;
            if split_name(name.trim()) != (element.prefix.clone(), element.name.clone()) {
                return Err(broken());
            }
            stack
                .last_mut()
                .ok_or_else(broken)?
                .children
                .push(Node::Element(element));
            rest = left;
        } else if let Some(tag) = rest.strip_prefix('<') {
            let end = tag_end(tag)?;
            let (element, closed) = open(&tag[..end])?;
            count += 1;
            if count > ELEMENTS || stack.len() > DEPTH {
                return Err("That document is too large".to_owned());
            }
            if closed {
                stack[top].children.push(Node::Element(element));
            } else {
                stack.push(element);
            }
            rest = &tag[end + 1..];
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            stack[top]
                .children
                .push(Node::Text(unescape(&rest[..end], entity)));
            rest = &rest[end..];
        }
    }
    let [document] = <[Element; 1]>::try_from(stack).map_err(|_| broken())?;
    document
        .children
        .into_iter()
        .find_map(|child| match child {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
        .ok_or_else(broken)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_text_and_attributes_are_read() {
        let root = parse(
            "<?xml version=\"1.0\"?><!-- c --><a x='1 > 0' y=\"&amp;\"><b>one &lt;two&gt; &#x41;</b><ns:c><![CDATA[<raw>]]></ns:c><d/></a>",
        )
        .unwrap();
        assert_eq!(root.attribute("x"), Some("1 > 0"));
        assert_eq!(root.attribute("y"), Some("&"));
        assert_eq!(root.child("", "b").unwrap().text(), "one <two> A");
        assert_eq!(root.child("ns", "c").unwrap().text(), "<raw>");
        assert!(root.child("", "d").is_some() && root.child("", "c").is_none());
    }

    #[test]
    fn entities_from_a_doctype_are_never_expanded_and_broken_text_is_refused() {
        let root = parse(
            "<!DOCTYPE a [<!ENTITY x SYSTEM \"file:///c:/secret\"><!ENTITY y \">\">]><a>&x;</a>",
        )
        .unwrap();
        assert_eq!(root.text(), "&x;");
        for bad in [
            "<a><b></a></b>",
            "<a>",
            "</a>",
            "plain",
            "<a x=1></a>",
            "<a <b/>></a>",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&"<a>".repeat(200)).is_err());
    }
}
