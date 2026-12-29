//! Pictures and video for the interface. It asks for fsmedia://…/<server>/<path>, and this
//! gets it with that server's token, so neither the token nor the server's own pages are ever
//! in the interface. A server can only answer with media: anything else is refused here.
use crate::api::{self, Api};
use crate::net;
use crate::{Error, Result};
use http::header::{self, HeaderMap, HeaderValue};
use reqwest::{Method, Response};
use std::time::Duration;

/// How much of a video goes in one answer. The player asks for the next part itself.
const PART: u64 = 4 * 1024 * 1024;
const MOST_PICTURE: usize = 64 * 1024 * 1024;

const PLACES: [&str; 6] = ["/_content/", "/api/users/", "/api/video", "/api/image", "/api/game/", "/api/collections/"];

/// The type as the page gets it, or None for one it doesn't. SVG is left out: it's a document.
fn allowed(kind: &str) -> Option<&'static str> {
    let kind = kind.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    ["image/jpeg", "image/png", "image/webp", "image/gif", "image/avif", "video/mp4", "video/webm", "video/quicktime", "video/x-m4v", "audio/mp4", "audio/mpeg"]
        .into_iter().find(|k| *k == kind)
}

pub struct Media {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

/// The range a player asked for, cut to one part. None: this isn't one we pass on.
fn part_of(range: &str) -> Option<(u64, u64)> {
    let (from, to) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    let from: u64 = from.parse().ok()?;
    let to: u64 = if to.is_empty() { u64::MAX } else { to.parse().ok()? };
    (from <= to).then(|| (from, to.min(from.saturating_add(PART - 1))))
}

pub async fn get(api: &Api, token: &str, path_and_query: &str, range: Option<&str>) -> Result<Media> {
    let (path, query) = path_and_query.split_once('?').unwrap_or((path_and_query, ""));
    if !PLACES.iter().any(|p| path.starts_with(p)) || query.contains('#') || query.len() > 1000 {
        return Err(Error::new("path", "That isn't a picture or a video."));
    }
    // A picture is asked for whole. A player always asks with a range, from its first request.
    let range = match range {
        Some(r) => Some(part_of(r).ok_or_else(|| Error::new("range", "That part can't be asked for."))?),
        None => None,
    };
    let range_header = range.map(|(a, b)| format!("bytes={a}-{b}"));
    let pairs: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
    let mut request = api.request(Method::GET, path, Some(token))?.query(&pairs).timeout(Duration::from_secs(120));
    if let Some(r) = &range_header {
        request = request.header(header::RANGE, r);
    }
    let mut response = request.send().await.map_err(net::failed)?;
    if response.status().is_redirection() {
        response = follow(api, &response, range_header.as_deref()).await?;
    }
    if !response.status().is_success() {
        return Err(match api::answer(response).await {
            Err(e) => e,
            Ok(_) => Error::new("server", "The server had a problem."),
        });
    }
    let kind = response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).and_then(allowed)
        .ok_or_else(|| Error::new("type", "That isn't a picture or a video."))?;
    let status = response.status().as_u16();
    let mut headers = HeaderMap::new();
    for name in [header::CONTENT_RANGE, header::ETAG, header::LAST_MODIFIED] {
        if let Some(v) = response.headers().get(&name) {
            headers.insert(name, v.clone());
        }
    }
    let most = match (range, status) {
        (Some(_), 206) => PART as usize,
        // The server doesn't do ranges, and a whole video doesn't fit in one answer.
        (Some(_), _) if !kind.starts_with("image/") => return Err(Error::new("range", "This server can't play that in the app.")),
        _ => MOST_PICTURE,
    };
    let body = api::read(response, most).await?;
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; sandbox"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(Media { status, headers, body })
}

/// Media kept in a bucket: once, to another place, without the token.
async fn follow(api: &Api, response: &Response, range: Option<&str>) -> Result<Response> {
    let circle = || Error::new("redirect", "The server sent the app in a circle.");
    let to = response.headers().get(header::LOCATION).and_then(|v| v.to_str().ok())
        .and_then(|l| response.url().join(l).ok()).ok_or_else(circle)?;
    if api.address.is_same_place(&to) {
        return Err(circle());
    }
    let mut request = net::elsewhere(&api.address, &to).await?.get(to).timeout(Duration::from_secs(120));
    if let Some(r) = range {
        request = request.header(header::RANGE, r);
    }
    let response = request.send().await.map_err(net::failed)?;
    if response.status().is_redirection() { Err(circle()) } else { Ok(response) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts() {
        assert_eq!(part_of("bytes=0-"), Some((0, PART - 1)));
        assert_eq!(part_of("bytes=5-9"), Some((5, 9)));
        assert_eq!(part_of("bytes=18446744073709551615-"), Some((u64::MAX, u64::MAX)));
        for r in ["bytes=-5", "bytes=9-5", "bytes=0-1,4-5", "items=0-1", "bytes=a-b", ""] {
            assert_eq!(part_of(r), None, "{r}");
        }
    }

    #[test]
    fn only_media() {
        assert_eq!(allowed("image/PNG; charset=x"), Some("image/png"));
        for kind in ["text/html", "image/svg+xml", "application/javascript", "", "text/plain", "application/octet-stream"] {
            assert_eq!(allowed(kind), None);
        }
    }
}
