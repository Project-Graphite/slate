use super::address;
use super::time;
use super::xml::{self, Element};

const TITLE: usize = 300;
const ITEMS: usize = 50;
const BLOCKS: usize = 200;

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub key: String,
    pub title: String,
    pub link: Option<String>,
    pub at: u64,
    pub picture: Option<String>,
    pub body: String,
    pub meta: String,
}

fn named(name: &str) -> Option<char> {
    xml::entity(name).or_else(|| {
        Some(match name {
            "nbsp" => ' ',
            "ndash" => '–',
            "mdash" => '—',
            "hellip" => '…',
            "lsquo" => '‘',
            "rsquo" => '’',
            "ldquo" => '“',
            "rdquo" => '”',
            "laquo" => '«',
            "raquo" => '»',
            "copy" => '©',
            "reg" => '®',
            "trade" => '™',
            "euro" => '€',
            "pound" => '£',
            "middot" => '·',
            "bull" => '•',
            "deg" => '°',
            "times" => '×',
            "eacute" => 'é',
            _ => return None,
        })
    })
}

fn hidden(letter: char) -> bool {
    letter.is_control() && !letter.is_whitespace()
        || matches!(letter, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{feff}' | '\u{00ad}')
}

fn tidy(text: &str) -> String {
    unescape(text)
        .chars()
        .filter(|letter| !hidden(*letter))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn unescape(text: &str) -> String {
    xml::unescape(text, named)
}

enum Piece<'a> {
    Text(&'a str),
    Tag {
        name: String,
        closing: bool,
        inside: &'a str,
    },
}

fn pieces(html: &str) -> Vec<Piece<'_>> {
    let mut found = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.split_once("-->").map_or("", |(_, left)| left);
            continue;
        }
        let starts_tag = rest.strip_prefix('<').is_some_and(|tag| {
            tag.starts_with(|letter: char| {
                letter.is_ascii_alphabetic() || letter == '/' || letter == '!'
            })
        });
        if starts_tag && let Some(end) = rest.find('>') {
            let inside = &rest[1..end];
            let (closing, body) = inside
                .strip_prefix('/')
                .map_or((false, inside), |body| (true, body));
            let name = body
                .split(|letter: char| !letter.is_ascii_alphanumeric())
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            found.push(Piece::Tag {
                name,
                closing,
                inside,
            });
            rest = &rest[end + 1..];
            continue;
        }
        let end = rest
            .char_indices()
            .skip(1)
            .find(|(_, letter)| *letter == '<')
            .map_or(rest.len(), |(at, _)| at);
        found.push(Piece::Text(&rest[..end]));
        rest = &rest[end..];
    }
    found
}

pub fn plain(html: &str) -> String {
    let joined = pieces(html)
        .into_iter()
        .map(|piece| match piece {
            Piece::Text(text) => text,
            Piece::Tag { .. } => " ",
        })
        .collect::<String>();
    let mut clean = tidy(&joined);
    if let Some((at, _)) = clean.char_indices().nth(TITLE) {
        clean.truncate(at);
        clean.push('…');
    }
    clean
}

pub fn paragraphs(html: &str, whole_page: bool) -> Vec<String> {
    let found = pieces(html);
    let article = found
        .iter()
        .any(|piece| matches!(piece, Piece::Tag { name, closing: false, .. } if name == "article"));
    let mut blocks = Vec::new();
    let mut current = String::new();
    let (mut skipped, mut marked, mut inside_article) = (0_usize, 0_usize, 0_usize);
    for piece in found {
        match piece {
            Piece::Text(text) => {
                if skipped == 0 && (!whole_page || marked > 0 && (!article || inside_article > 0)) {
                    current.push_str(text);
                }
            }
            Piece::Tag { name, closing, .. } => {
                let count = |depth: usize| {
                    if closing {
                        depth.saturating_sub(1)
                    } else {
                        depth + 1
                    }
                };
                match name.as_str() {
                    "script" | "style" | "noscript" | "svg" | "nav" | "footer" | "aside"
                    | "form" | "figcaption" | "button" => skipped = count(skipped),
                    "article" => inside_article = count(inside_article),
                    "p" | "li" | "h1" | "h2" | "h3" | "h4" | "blockquote" | "pre" | "div"
                    | "br" | "ul" | "ol" | "tr" => {
                        let block = tidy(&current);
                        current.clear();
                        if !block.is_empty() && blocks.len() < BLOCKS {
                            blocks.push(block);
                        }
                        if !matches!(name.as_str(), "div" | "br" | "ul" | "ol" | "tr") {
                            marked = count(marked);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let block = tidy(&current);
    if !block.is_empty() {
        blocks.push(block);
    }
    blocks
}

fn attribute(inside: &str, wanted: &str) -> Option<String> {
    let lower = inside.to_ascii_lowercase();
    let at = lower.find(&format!(" {wanted}="))? + wanted.len() + 2;
    let value = &inside[at..];
    let quote = value.chars().next()?;
    let value = if matches!(quote, '"' | '\'') {
        value[1..].split(quote).next()?
    } else {
        value.split_whitespace().next()?
    };
    Some(unescape(value))
}

fn first_picture(html: &str) -> Option<String> {
    pieces(html).into_iter().find_map(|piece| match piece {
        Piece::Tag { name, inside, .. }
            if name == "img" && attribute(inside, "width").is_none_or(|width| width != "1") =>
        {
            attribute(inside, "src")
        }
        _ => None,
    })
}

fn is_picture(element: &Element) -> bool {
    element.attribute("medium") == Some("image")
        || element
            .attribute("type")
            .is_some_and(|kind| kind.starts_with("image/"))
}

fn attached(entry: &Element) -> Option<String> {
    let mut media = Vec::new();
    for name in ["thumbnail", "content", "group"] {
        media.extend(
            entry
                .elements()
                .filter(|element| element.prefix == "media" && element.name == name),
        );
    }
    media
        .iter()
        .find_map(|element| match element.name.as_str() {
            "thumbnail" => element.attribute("url"),
            "group" => element.child("media", "thumbnail")?.attribute("url"),
            _ => element.attribute("url").filter(|_| is_picture(element)),
        })
        .or_else(|| {
            entry
                .elements()
                .filter(|element| element.name == "enclosure" || element.name == "link")
                .find(|element| is_picture(element))
                .and_then(|element| element.attribute("url").or(element.attribute("href")))
        })
        .map(str::to_owned)
}

pub fn parse(text: &str, base: &str) -> Result<(String, Vec<Item>), String> {
    let root = xml::parse(text).map_err(|_| "That is not an RSS or Atom feed".to_owned())?;
    let atom = root.name == "feed";
    if !atom && root.name != "rss" && root.name != "RDF" {
        return Err("That is not an RSS or Atom feed".to_owned());
    }
    let channel = root.child("", "channel").unwrap_or(&root);
    let named = channel
        .elements()
        .find(|element| element.name == "title")
        .map(|title| plain(&title.text()))
        .unwrap_or_default();
    let mut entries = Vec::new();
    root.all(if atom { "entry" } else { "item" }, &mut entries);
    let items = entries
        .into_iter()
        .filter_map(|entry| {
            let own = |name: &str| {
                entry
                    .elements()
                    .find(|element| element.prefix.is_empty() && element.name == name)
                    .or_else(|| entry.elements().find(|element| element.name == name))
            };
            let written = |name: &str| own(name).map(|element| element.text().trim().to_owned());
            let link = if atom {
                entry
                    .elements()
                    .filter(|element| element.name == "link")
                    .find(|element| matches!(element.attribute("rel"), None | Some("alternate")))
                    .and_then(|element| element.attribute("href"))
                    .map(str::to_owned)
            } else {
                written("link").filter(|link| !link.is_empty()).or_else(|| {
                    own("guid")
                        .filter(|guid| guid.attribute("isPermaLink") != Some("false"))
                        .map(|guid| guid.text().trim().to_owned())
                        .filter(|guid| guid.starts_with("http"))
                })
            }
            .and_then(|link| address::join(base, &link));
            let body = entry
                .child("content", "encoded")
                .or_else(|| own("content").filter(|content| content.prefix.is_empty()))
                .or_else(|| own("description"))
                .or_else(|| own("summary"))
                .map(|content| {
                    if content.attribute("type") == Some("xhtml") {
                        content.markup()
                    } else {
                        content.text()
                    }
                })
                .unwrap_or_default();
            let title = plain(&written("title").unwrap_or_default());
            let title = if title.is_empty() {
                plain(&body)
            } else {
                title
            };
            if title.is_empty() {
                return None;
            }
            let key = written(if atom { "id" } else { "guid" })
                .filter(|key| !key.is_empty())
                .or_else(|| link.clone())
                .unwrap_or_else(|| title.clone());
            let at = written(if atom { "published" } else { "pubDate" })
                .or_else(|| written("updated"))
                .or_else(|| written("date"))
                .and_then(|date| time::read(&date))
                .unwrap_or_default();
            let picture = attached(entry)
                .or_else(|| first_picture(&body))
                .and_then(|picture| address::join(base, &picture));
            Some(Item {
                key,
                title,
                link,
                at,
                picture,
                body,
                meta: String::new(),
            })
        })
        .take(ITEMS)
        .collect();
    Ok((named, items))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_rss_item_keeps_its_title_link_date_and_picture() {
        let (name, items) = parse(
            r#"<rss version="2.0" xmlns:media="m" xmlns:content="c"><channel><title>News &amp; more</title>
            <item><title><![CDATA[A <b>bold</b> &ndash; title]]></title><link>/one</link><guid isPermaLink="false">1</guid>
            <pubDate>Thu, 01 Jan 2026 12:00:00 GMT</pubDate><description>short</description>
            <content:encoded><![CDATA[<p>Long <img src="pic.jpg"></p>]]></content:encoded></item>
            <item><title>Two</title><media:thumbnail url="https://cdn.test/t.jpg"/></item></channel></rss>"#,
            "https://example.com/feed",
        )
        .unwrap();
        assert_eq!(name, "News & more");
        assert_eq!(items[0].title, "A bold – title");
        assert_eq!(items[0].link.as_deref(), Some("https://example.com/one"));
        assert_eq!(
            (items[0].at, items[0].key.as_str()),
            (1_767_268_800_000, "1")
        );
        assert_eq!(
            items[0].picture.as_deref(),
            Some("https://example.com/pic.jpg")
        );
        assert_eq!(items[1].picture.as_deref(), Some("https://cdn.test/t.jpg"));
    }

    #[test]
    fn an_atom_entry_reads_its_alternate_link_and_xhtml() {
        let (_, items) = parse(
            r#"<feed xmlns="a"><title>T</title><entry><id>x</id><title>Hi</title>
            <link rel="self" href="s"/><link href="p"/><updated>2026-01-01T12:00:00Z</updated>
            <content type="xhtml"><div><p>One</p><p>Two</p></div></content></entry></feed>"#,
            "https://example.com/blog/atom.xml",
        )
        .unwrap();
        assert_eq!(items[0].link.as_deref(), Some("https://example.com/blog/p"));
        assert_eq!(paragraphs(&items[0].body, false), ["One", "Two"]);
        assert!(parse("<html></html>", "https://a/").is_err());
    }

    #[test]
    fn a_page_gives_only_the_article_text() {
        let page = "<html><head><style>p{}</style></head><body><nav><p>Menu</p></nav><p>Outside</p><article><h1>Head</h1><script>var a='<p>no</p>'</script><p>Body &amp; soul\u{202e}</p></article></body></html>";
        assert_eq!(paragraphs(page, true), ["Head", "Body & soul"]);
        assert_eq!(plain("a < b <i>c</i>"), "a < b c");
    }
}
