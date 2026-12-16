//! Conservative web URL recognition for captures. Homebase keeps the original
//! URL and derives a normalized form only to suggest duplicates; meaningful
//! query parameters are never dropped.

pub const MAX_URL_CHARS: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebUrl {
    /// As entered (outer whitespace removed).
    pub original: String,
    /// Lowercase scheme and host, default port and fragment removed, empty
    /// path written as `/`. Path and query are kept byte for byte.
    pub normalized: String,
}

/// Recognizes an absolute http(s) URL without credentials, whitespace or
/// control characters. Anything else is not treated as a URL.
pub fn parse(value: &str) -> Option<WebUrl> {
    let original = value.trim();
    if original.is_empty()
        || original.chars().count() > MAX_URL_CHARS
        || original
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '\\'))
    {
        return None;
    }
    let (scheme, rest) = original.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => "80",
        "https" => "443",
        _ => return None,
    };
    let split = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(split);
    if authority.contains('@') || authority.is_empty() {
        return None;
    }
    let (host, port) = split_port(authority)?;
    if !valid_host(host) {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let without_fragment = tail.split('#').next().unwrap_or_default();
    let path_and_query = if without_fragment.is_empty() || without_fragment.starts_with('?') {
        format!("/{without_fragment}")
    } else {
        without_fragment.to_owned()
    };
    let port = match port {
        Some(port) if port != default_port => format!(":{port}"),
        _ => String::new(),
    };
    Some(WebUrl {
        original: original.to_owned(),
        normalized: format!("{scheme}://{host}{port}{path_and_query}"),
    })
}

fn split_port(authority: &str) -> Option<(&str, Option<&str>)> {
    if authority.starts_with('[') {
        // IPv6 literal: keep conservative and accept only the bracketed form.
        let end = authority.find(']')?;
        let (host, rest) = authority.split_at(end + 1);
        return match rest.strip_prefix(':') {
            Some(port) => valid_port(port).then_some((host, Some(port))),
            None if rest.is_empty() => Some((host, None)),
            None => None,
        };
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => valid_port(port).then_some((host, Some(port))),
        None => Some((authority, None)),
    }
}

fn valid_port(port: &str) -> bool {
    !port.is_empty() && port.len() <= 5 && port.parse::<u16>().is_ok_and(|p| p > 0)
}

fn valid_host(host: &str) -> bool {
    if host.starts_with('[') {
        return host.len() > 2
            && host[1..host.len() - 1]
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.');
    }
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('.')
        && !host.contains("..")
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '.' | '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalized(value: &str) -> Option<String> {
        parse(value).map(|url| url.normalized)
    }

    #[test]
    fn recognizes_web_urls_conservatively() {
        assert_eq!(
            normalized("  HTTPS://Example.COM  ").as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            normalized("https://example.com:443/Path?b=2&a=1#frag").as_deref(),
            Some("https://example.com/Path?b=2&a=1")
        );
        assert_eq!(
            normalized("http://example.com:8080?x=1").as_deref(),
            Some("http://example.com:8080/?x=1")
        );
        assert_eq!(
            normalized("https://www.youtube.com/watch?v=abc").as_deref(),
            Some("https://www.youtube.com/watch?v=abc")
        );
        assert_ne!(
            normalized("https://www.youtube.com/watch?v=abc"),
            normalized("https://www.youtube.com/watch?v=abd")
        );
        assert!(parse("https://[::1]:8443/x").is_some());
        assert_eq!(
            parse(" https://a.b/c ").unwrap().original,
            "https://a.b/c".to_owned()
        );
        for bad in [
            "example.com",
            "ftp://example.com",
            "javascript:alert(1)",
            "https://user:pw@example.com",
            "https://",
            "https://exa mple.com",
            "https://example.com/a b",
            "https://example.com:99999",
            "https://..com",
            "file:///etc/hosts",
            "read https://example.com",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
        assert!(parse(&format!("https://a.b/{}", "x".repeat(2048))).is_none());
    }
}
