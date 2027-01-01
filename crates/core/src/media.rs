//! Pictures and video for the interface. It asks for fsmedia://…/<server>/<path>, and this
//! gets it with that server's token, so neither the token nor the server's own pages are ever
//! in the interface. A server can only answer with media: anything else is refused here.
use crate::api::{self, Api};
use crate::net;
use crate::{Error, Result};
use http::header::{self, HeaderMap, HeaderValue};
use reqwest::{Method, Response, StatusCode};
use std::time::Duration;

/// How much of a video goes in one answer. The player asks for the next part itself.
const PART: u64 = 4 * 1024 * 1024;
const MOST_PICTURE: usize = 64 * 1024 * 1024;

const PLACES: [&str; 6] = ["/_content/", "/api/users/", "/api/video", "/api/image", "/api/game/", "/api/collections/"];

/// The type as the page gets it, or None for one it doesn't. SVG is left out: it's a document.
pub(crate) fn allowed(kind: &str) -> Option<&'static str> {
    let kind = kind.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    ["image/jpeg", "image/png", "image/webp", "image/gif", "image/avif", "video/mp4", "video/webm", "video/quicktime", "video/x-m4v", "audio/mp4", "audio/mpeg"]
        .into_iter().find(|k| *k == kind)
}

/// The type of a file in a bucket, which may say no more than that it is one, by its name.
pub(crate) fn named(path: &str) -> Option<&'static str> {
    Some(match path.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "mp4" => "video/mp4",
        "m4v" => "video/x-m4v",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        _ => return None,
    })
}

pub struct Media {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
    /// How long the server says it stays the same, for one that may be kept at all.
    pub keep: Option<Duration>,
}

impl Media {
    /// A picture that was kept. The page may use it again for a minute without asking here.
    pub(crate) fn picture(kind: &'static str, body: Vec<u8>) -> Media {
        let mut headers = safe(kind);
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=60"));
        Media { status: 200, headers, body, keep: None }
    }

    /// One of many that are each shown for a moment, and never again.
    pub(crate) fn passing(body: Vec<u8>) -> Media {
        Media { status: 200, headers: safe("image/jpeg"), body, keep: None }
    }

    pub(crate) fn kind(&self) -> Option<&'static str> {
        self.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).and_then(allowed)
    }

    pub(crate) fn etag(&self) -> Option<&str> {
        self.headers.get(header::ETAG).and_then(|v| v.to_str().ok())
    }
}

/// What came of asking whether a picture is still the same.
pub enum Again {
    Same(Option<Duration>),
    New(Media),
}

/// What every answer to the page says of itself.
fn safe(kind: &'static str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; sandbox"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers
}

/// Fireshare says "private" of what not everyone who is signed in may see.
fn may_keep(headers: &HeaderMap) -> Option<Duration> {
    let said = headers.get_all(header::CACHE_CONTROL).iter().filter_map(|v| v.to_str().ok()).collect::<Vec<_>>().join(",").to_ascii_lowercase();
    let mut rules = said.split(',').map(str::trim);
    if rules.clone().any(|r| r == "no-store" || r.starts_with("private")) {
        return None;
    }
    let week = 7 * 24 * 60 * 60;
    Some(Duration::from_secs(rules.find_map(|r| r.strip_prefix("max-age=")?.parse::<u64>().ok()).unwrap_or(0).min(week)))
}

/// The range a player asked for, cut to one part. None: this isn't one we pass on.
pub(crate) fn part_of(range: &str) -> Option<(u64, u64)> {
    let (from, to) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    let from: u64 = from.parse().ok()?;
    let to: u64 = if to.is_empty() { u64::MAX } else { to.parse().ok()? };
    (from <= to).then(|| (from, to.min(from.saturating_add(PART - 1))))
}

pub async fn get(api: &Api, token: &str, path_and_query: &str, range: Option<&str>) -> Result<Media> {
    whole(fetch(api, Some(token), path_and_query, range, None).await?)
}

/// What a server shows anyone, asked for without a token.
pub(crate) async fn open_to_all(api: &Api, path_and_query: &str) -> Result<Media> {
    whole(fetch(api, None, path_and_query, None, None).await?)
}

fn whole(got: Again) -> Result<Media> {
    match got {
        Again::New(m) => Ok(m),
        Again::Same(_) => Err(Error::new("server", "The server had a problem.")),
    }
}

/// A picture that was kept, by the mark the server gave it.
pub async fn again(api: &Api, token: &str, path_and_query: &str, etag: Option<&str>) -> Result<Again> {
    fetch(api, Some(token), path_and_query, None, etag).await
}

async fn fetch(api: &Api, token: Option<&str>, path_and_query: &str, range: Option<&str>, etag: Option<&str>) -> Result<Again> {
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
    let mut request = api.request(Method::GET, path, token)?.query(&pairs).timeout(Duration::from_secs(120));
    let mut headers = HeaderMap::new();
    if let Some(r) = range_header.as_deref().and_then(|r| HeaderValue::from_str(r).ok()) {
        headers.insert(header::RANGE, r);
    }
    request = request.headers(headers.clone());
    if let Some(etag) = etag {
        request = request.header(header::IF_NONE_MATCH, etag);
    }
    let mut response = request.send().await.map_err(net::failed)?;
    let keep = may_keep(response.headers());
    if etag.is_some() && response.status() == StatusCode::NOT_MODIFIED {
        return Ok(Again::Same(keep));
    }
    let moved = response.status().is_redirection();
    if moved {
        response = follow(api, &response, &headers, Some(Duration::from_secs(120))).await?;
    }
    if !response.status().is_success() {
        return Err(match api::answer(response).await {
            Err(e) => e,
            Ok(_) => Error::new("server", "The server had a problem."),
        });
    }
    let mut got = take(response, range, moved, MOST_PICTURE).await?;
    got.keep = keep;
    Ok(Again::New(got))
}

/// A good answer as the page gets it, if it is a picture or a video. `moved`: from a place that
/// may not say which, and then its name does.
pub(crate) async fn take(response: Response, range: Option<(u64, u64)>, moved: bool, most_whole: usize) -> Result<Media> {
    let said = response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    let vague = moved && ["", "application/octet-stream", "binary/octet-stream"].contains(&said);
    let kind = if vague { named(response.url().path()) } else { allowed(said) }
        .ok_or_else(|| Error::new("type", "That isn't a picture or a video."))?;
    let status = response.status().as_u16();
    let mut headers = safe(kind);
    for name in [header::CONTENT_RANGE, header::ETAG, header::LAST_MODIFIED] {
        if let Some(v) = response.headers().get(&name) {
            headers.insert(name, v.clone());
        }
    }
    let most = match (range, status) {
        (Some(_), 206) => PART as usize,
        // The server doesn't do ranges, and a whole video doesn't fit in one answer.
        (Some(_), _) if !kind.starts_with("image/") => return Err(Error::new("range", "This server can't play that in the app.")),
        _ => most_whole,
    };
    let body = api::read(response, most).await?;
    Ok(Media { status, headers, body, keep: None })
}

/// The file itself, to be saved: from `from` on, unless it isn't the one with this mark any more.
/// It takes as long as it takes, while something keeps coming.
pub(crate) async fn open(api: &Api, token: &str, path_and_query: &str, from: Option<u64>, mark: Option<&str>) -> Result<Response> {
    let mut headers = HeaderMap::new();
    if let Some(range) = from.and_then(|from| HeaderValue::from_str(&format!("bytes={from}-")).ok()) {
        headers.insert(header::RANGE, range);
        if let Some(mark) = mark.and_then(|m| HeaderValue::from_str(m).ok()) {
            headers.insert(header::IF_RANGE, mark);
        }
    }
    let (path, query) = path_and_query.split_once('?').unwrap_or((path_and_query, ""));
    let pairs: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
    let mut response = api.request(Method::GET, path, Some(token))?.query(&pairs).headers(headers.clone()).send().await.map_err(net::failed)?;
    if response.status().is_redirection() {
        response = follow(api, &response, &headers, None).await?;
    }
    if !response.status().is_success() {
        return Err(match api::answer(response).await {
            Err(e) => e,
            Ok(_) => Error::new("server", "The server had a problem."),
        });
    }
    // The page of a sign-in in front of the server, say.
    let said = response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    if said.starts_with("text/") || said.contains("json") || said.contains("xml") {
        return Err(Error::new("type", "That isn't a picture or a video."));
    }
    Ok(response)
}

/// A recording on this PC, a part at a time as from a server.
pub(crate) async fn local(path: &std::path::Path, range: Option<&str>) -> Result<Media> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let gone = |_| Error::new("gone", "That recording isn't there any more.");
    let mut file = tokio::fs::File::open(path).await.map_err(gone)?;
    let size = file.metadata().await.map_err(gone)?.len();
    let (from, to) = part_of(range.unwrap_or("bytes=0-")).filter(|(from, _)| *from < size).ok_or_else(|| Error::new("range", "That part can't be asked for."))?;
    let to = to.min(size - 1);
    file.seek(std::io::SeekFrom::Start(from)).await.map_err(gone)?;
    let mut body = Vec::with_capacity((to - from + 1) as usize);
    file.take(to - from + 1).read_to_end(&mut body).await.map_err(gone)?;
    stretch("video/mp4", from, size, body)
}

/// A part of something that is on this PC.
fn stretch(kind: &'static str, from: u64, size: u64, body: Vec<u8>) -> Result<Media> {
    let mut headers = safe(kind);
    // The file may have become shorter since: the answer says what is really in it.
    let said = format!("bytes {from}-{}/{size}", from + (body.len() as u64).max(1) - 1);
    headers.insert(header::CONTENT_RANGE, HeaderValue::from_str(&said).map_err(|_| Error::new("range", ""))?);
    Ok(Media { status: 206, headers, body, keep: None })
}

/// A file of a private message, which is encrypted on this PC. `read` opens a part of it.
pub(crate) fn opened(kind: &str, size: u64, range: Option<&str>, read: impl FnOnce(u64, u64) -> Result<Vec<u8>>) -> Result<Media> {
    let kind = allowed(kind).ok_or_else(|| Error::new("type", "That isn't a picture or a video."))?;
    if range.is_none() && kind.starts_with("image/") {
        if size > MOST_PICTURE as u64 {
            return Err(Error::new("type", "That picture is too large to show."));
        }
        return Ok(Media { status: 200, headers: safe(kind), body: read(0, size)?, keep: None });
    }
    let (from, to) = part_of(range.unwrap_or("bytes=0-")).filter(|(from, _)| *from < size).ok_or_else(|| Error::new("range", "That part can't be asked for."))?;
    stretch(kind, from, size, read(from, to.saturating_add(1).min(size))?)
}

/// Media kept in a bucket: once, to another place, without the token.
async fn follow(api: &Api, response: &Response, headers: &HeaderMap, within: Option<Duration>) -> Result<Response> {
    let circle = || Error::new("redirect", "The server sent the app in a circle.");
    let to = response.headers().get(header::LOCATION).and_then(|v| v.to_str().ok())
        .and_then(|l| response.url().join(l).ok()).ok_or_else(circle)?;
    // A bucket can be behind the same name as the server, at a path of its own.
    if api.address.is_same_place(&to) && to.path() == response.url().path() {
        return Err(circle());
    }
    let leads = net::elsewhere(&api.address, &to, api.stranger).await?;
    let mut request = api.bucket(leads)?.get(to).headers(headers.clone());
    if let Some(within) = within {
        request = request.timeout(within);
    }
    let response = request.send().await.map_err(net::failed)?;
    match response.status() {
        s if s.is_success() => Ok(response),
        s if s.is_redirection() => Err(circle()),
        // Not the server's own words, and nothing to do with this sign-in.
        _ => Err(Error::new("bucket", "The place this server keeps its files didn't give this one. Try again in a minute.")),
    }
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

    #[tokio::test]
    async fn a_file_here() {
        let file = std::env::temp_dir().join(format!("fireshare-local-{:x}.mp4", rand::random::<u64>()));
        std::fs::write(&file, b"0123456789").unwrap();
        for (range, body, said) in [(None, "0123456789", "bytes 0-9/10"), (Some("bytes=4-6"), "456", "bytes 4-6/10"), (Some("bytes=8-"), "89", "bytes 8-9/10")] {
            let m = local(&file, range).await.unwrap();
            assert_eq!((m.status, m.body.as_slice(), m.headers[header::CONTENT_RANGE].to_str().unwrap()), (206, body.as_bytes(), said));
        }
        for range in ["bytes=10-", "bytes=-3", "x"] {
            assert_eq!(local(&file, Some(range)).await.err().unwrap().code, "range");
        }
        std::fs::remove_file(&file).unwrap();
        assert_eq!(local(&file, None).await.err().unwrap().code, "gone");
    }

    #[test]
    fn what_may_be_kept() {
        let said = |text: &str| {
            let mut h = HeaderMap::new();
            h.insert(header::CACHE_CONTROL, HeaderValue::from_str(text).unwrap());
            may_keep(&h).map(|d| d.as_secs())
        };
        assert_eq!(said("no-cache, must-revalidate"), Some(0));
        assert_eq!(said("public, max-age=86400"), Some(86400));
        assert_eq!(said("public, max-age=31536000, immutable"), Some(604_800));
        assert_eq!((said("Private, no-cache"), said("no-store"), said("private, max-age=3600")), (None, None, None));
        assert_eq!(may_keep(&HeaderMap::new()), Some(Duration::ZERO));
    }

    #[test]
    fn a_name_says_the_type() {
        assert_eq!(named("/bucket/videos/a1/original.MP4"), Some("video/mp4"));
        for path in ["/bucket/original.html", "/bucket/original.svg", "/bucket/original", "/"] {
            assert_eq!(named(path), None, "{path}");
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
