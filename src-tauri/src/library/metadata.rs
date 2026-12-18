//! Local resource metadata: a readable title and a content type derived from
//! the URL or file name alone. Homebase makes no network request for it.
//!
//! Hook for a future opt-in link preview: [`remote_lookup`] is where a fetch
//! of the page's `<title>`, description and preview image would go once the
//! user has approved an HTTP dependency and turned previews on in Settings.
//! It must stay opt-in, time-limited, refuse private and loopback addresses
//! (SSRF), never send cookies, and fall back to [`for_link`] on any failure.
//! Until then it returns `None` and every caller works from local data only.

use serde::Serialize;

use crate::resources::{self, ContentType};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Derived from the URL or file name on this device.
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub title: String,
    pub content_type: ContentType,
    /// The site without `www.` (links only).
    pub site: Option<String>,
    pub source: Source,
}

/// Future opt-in network preview (see the module docs). Not implemented:
/// always `None`, so no request is ever made.
pub fn remote_lookup(_normalized_url: &str) -> Option<Metadata> {
    None
}

fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Decodes `%XX` escapes of printable ASCII; anything else is kept as is.
fn decode_percent(value: &str) -> String {
    let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                let code = high * 16 + low;
                if (0x20..0x7f).contains(&code) {
                    out.push(code);
                    index += 3;
                    continue;
                }
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A slug such as `database-storage_internals.html` as `Database storage internals`.
fn words(slug: &str) -> String {
    let decoded = decode_percent(slug);
    let stem = match decoded.rsplit_once('.') {
        Some((stem, extension))
            if !stem.is_empty()
                && extension.len() <= 5
                && extension.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            stem.to_owned()
        }
        _ => decoded,
    };
    let spaced: String = stem
        .chars()
        .map(|c| if matches!(c, '-' | '_' | '+') { ' ' } else { c })
        .collect();
    capitalize(&spaced.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// An id-like segment (`a1b2c3d4e5f6`, `12345`) says nothing to a reader.
fn opaque(segment: &str) -> bool {
    let digits = segment.chars().filter(char::is_ascii_digit).count();
    digits == segment.len() || (segment.len() >= 12 && digits * 3 >= segment.len())
}

fn site_of(normalized: &str) -> Option<String> {
    let host = resources::host(normalized)?;
    Some(host.strip_prefix("www.").unwrap_or(&host).to_owned())
}

/// The title Agent J's create gives a link without one (`host/path`), so
/// callers can tell a derived title from one the user typed.
pub fn raw_link_title(normalized: &str) -> String {
    let rest = normalized
        .split_once("://")
        .map_or(normalized, |(_, rest)| rest);
    let path = rest.split('?').next().unwrap_or(rest).trim_end_matches('/');
    path.chars().take(resources::MAX_TITLE_CHARS).collect()
}

/// Title and type from a normalized URL, without fetching it.
pub fn for_link(normalized: &str) -> Metadata {
    if let Some(remote) = remote_lookup(normalized) {
        return remote;
    }
    let site = site_of(normalized);
    let content_type = resources::infer_link_type(normalized);
    let path = normalized
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|index| &rest[index..]))
        .unwrap_or("/");
    let path = path.split('?').next().unwrap_or(path);
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let site_name = site.clone().unwrap_or_default();
    let title = match content_type {
        ContentType::Repository if segments.len() >= 2 => {
            format!("{}/{}", segments[0], segments[1])
        }
        ContentType::Video
            if site_name.ends_with("youtube.com") || site_name.ends_with("youtu.be") =>
        {
            "Video on YouTube".to_owned()
        }
        _ => segments
            .iter()
            .rev()
            .find(|segment| !opaque(segment))
            .map(|segment| words(segment))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| site_name.clone()),
    };
    Metadata {
        title: title.chars().take(resources::MAX_TITLE_CHARS).collect(),
        content_type,
        site,
        source: Source::Local,
    }
}

/// Title and type from a file name.
pub fn for_file(name: &str) -> Metadata {
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    let content_type = match extension.as_str() {
        "pdf" => ContentType::Pdf,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "svg" | "avif" => ContentType::Image,
        "epub" | "mobi" | "azw3" => ContentType::Book,
        "mp4" | "mov" | "mkv" | "webm" | "m4v" => ContentType::Video,
        "mp3" | "m4a" | "ogg" | "wav" | "flac" => ContentType::Podcast,
        _ => ContentType::File,
    };
    let title = words(name);
    Metadata {
        title: if title.is_empty() {
            name.to_owned()
        } else {
            title.chars().take(resources::MAX_TITLE_CHARS).collect()
        },
        content_type,
        site: None,
        source: Source::Local,
    }
}
