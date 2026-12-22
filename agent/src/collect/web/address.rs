pub struct Address<'a> {
    pub secure: bool,
    pub authority: &'a str,
    pub host: &'a str,
    pub port: u16,
    pub path: &'a str,
}

pub fn split(url: &str) -> Option<Address<'_>> {
    if url.len() > 4_096
        || url
            .chars()
            .any(|letter| letter.is_control() || letter == ' ' || letter == '"')
    {
        return None;
    }
    let (scheme, rest) = url.split_once("://")?;
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    if authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, port.parse().ok()?),
        _ => (authority, if secure { 443 } else { 80 }),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    (!host.is_empty()).then_some(Address {
        secure,
        authority,
        host,
        port,
        path: path.split('#').next().unwrap_or_default(),
    })
}

pub fn join(base: &str, reference: &str) -> Option<String> {
    let reference = reference.trim();
    let joined = if reference.contains("://") {
        reference.to_owned()
    } else {
        let from = split(base)?;
        let scheme = if from.secure { "https" } else { "http" };
        if let Some(rest) = reference.strip_prefix("//") {
            format!("{scheme}://{rest}")
        } else if reference.starts_with('/') {
            format!("{scheme}://{}{reference}", from.authority)
        } else {
            let path = from.path.split('?').next().unwrap_or_default();
            let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
            format!("{scheme}://{}{folder}/{reference}", from.authority)
        }
    };
    split(&joined).is_some().then_some(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_read_and_links_are_joined() {
        let read = split("https://example.com:8443/a/b?c#d").unwrap();
        assert_eq!(
            (read.host, read.port, read.path),
            ("example.com", 8443, "/a/b?c")
        );
        assert_eq!(split("http://[::1]/").unwrap().host, "::1");
        for bad in [
            "file:///c:/x",
            "javascript://a",
            "https://user:pass@host/",
            "https://",
            "http://a b/",
            "example.com",
        ] {
            assert!(split(bad).is_none(), "{bad}");
        }
        let base = "https://example.com/news/feed.xml";
        assert_eq!(
            join(base, "item?id=2").unwrap(),
            "https://example.com/news/item?id=2"
        );
        assert_eq!(join(base, "/x").unwrap(), "https://example.com/x");
        assert_eq!(
            join(base, "//cdn.test/x.png").unwrap(),
            "https://cdn.test/x.png"
        );
        assert!(join(base, "data://x").is_none());
    }
}
