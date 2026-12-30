//! What a link to any page is of, from what the page says of itself for previews (Open Graph),
//! and the video in it where there is one to play.
//!
//! Someone in a room chose where this goes, so it goes there as a stranger, as in cards.rs:
//! only over HTTPS and only to the internet, also wherever a page sends it on to. The interface
//! never gets an address to load by itself, but for the players of the sites in `player`.
use crate::cards::{line, plain, said};
use crate::media::{self, Media};
use crate::net::{self, Leads};
use crate::{Error, Result, address, api};
use futures_util::StreamExt;
use http::header::{self, HeaderMap, HeaderValue};
use reqwest::Response;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use url::Url;

/// What a page says of itself is at its top. Some have a lot of script before it.
const MOST_PAGE: usize = 2 * 1024 * 1024;
const MOST_ANSWER: usize = 256 * 1024;
const MOST_PICTURE: usize = 16 * 1024 * 1024;
const MOST_HOPS: usize = 5;
const MOST_KEPT: usize = 300;
const FRESH: Duration = Duration::from_secs(15 * 60);
/// Sites that only talk to browsers look for the first word. The rest is who it really is.
const AGENT: &str = concat!("Mozilla/5.0 (compatible; Hearth/", env!("CARGO_PKG_VERSION"), "; link preview)");

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    /// "page", or "picture" or "film" for a link to a file that is one.
    pub kind: &'static str,
    /// The link as it was posted.
    pub link: String,
    /// Where it led in the end. A page can call itself anything: this is where it is.
    pub shown: String,
    pub site: String,
    pub title: String,
    pub by: String,
    pub about: String,
    /// What to ask `media` for.
    pub picture: Option<String>,
    /// Whether its picture is one to show large.
    pub wide: bool,
    pub plays: Option<Plays>,
    /// The video's width for each of its height.
    pub ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "in", content = "at", rename_all = "lowercase")]
pub enum Plays {
    /// The site's own player, at this address.
    Frame(String),
    /// The app's player, with what to ask `media` for.
    File(String),
}

/// A page, and where what it shows is.
#[derive(Debug, Clone, PartialEq)]
struct Found {
    page: Page,
    /// Ways to the same picture, the best first.
    pictures: Vec<Url>,
    film: Option<Url>,
}

struct Kept {
    at: Instant,
    /// None: there was nothing to be had.
    found: Option<Found>,
}

pub struct Pages {
    kept: Mutex<HashMap<String, Kept>>,
    turn: tokio::sync::Semaphore,
    client: OnceLock<reqwest::Client>,
}

fn none() -> Error {
    Error::new("no_card", "That link has no preview.")
}

/// Where the app may go because of a link: a name on the internet, at its usual door. What the
/// name leads to is judged when it's looked up (`Leads::PublicOnly`).
fn may(url: &Url) -> bool {
    url.scheme() == "https" && url.port().is_none() && url.username().is_empty() && url.password().is_none()
        && url.host().is_some_and(|h| matches!(h, url::Host::Domain(_)) && !address::is_private(&h))
}

/// An address someone or some page wrote, with HTTPS whatever it says.
fn safe(at: std::result::Result<Url, url::ParseError>) -> Option<Url> {
    let mut url = at.ok()?;
    if url.scheme() == "http" {
        url.set_scheme("https").ok()?;
    }
    url.set_fragment(None);
    Some(url).filter(may)
}

fn key(link: &str, what: &str) -> String {
    Sha256::digest(format!("{what} {link}")).iter().map(|b| format!("{b:02x}")).collect()
}

fn shown(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

/// Text from a page. Some write `&amp;quot;`, which takes two turns.
fn words(text: &str, most: usize) -> String {
    line(&plain(text), most)
}

/// A site whose own player the app shows, for one video there.
#[derive(Debug, PartialEq)]
struct Player {
    site: &'static str,
    /// Where the site says what the video is.
    asks: Url,
    frame: String,
    pictures: Vec<String>,
    tall: bool,
}

/// `90`, `90s` or `1h2m3s`, in seconds.
fn seconds(text: &str) -> Option<u32> {
    let (mut all, mut n) = (0u32, String::new());
    for c in text.chars() {
        let each = match c {
            '0'..='9' => {
                n.push(c);
                continue;
            }
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        all = all.checked_add(n.parse::<u32>().ok()?.checked_mul(each)?)?;
        n.clear();
    }
    if n.is_empty() { Some(all) } else { all.checked_add(n.parse().ok()?) }.filter(|s| *s > 0)
}

/// The players here are also named in the `frame-src` of tauri.conf.json, which has the last word.
/// Everything put in an address is checked to be no more than an ID.
fn player(url: &Url) -> Option<Player> {
    let host = url.host_str()?;
    let host = host.strip_prefix("www.").or(host.strip_prefix("m.")).unwrap_or(host);
    let parts: Vec<&str> = url.path().trim_matches('/').split('/').collect();
    let query = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    let asks = |at: &str, of: String| Url::parse_with_params(at, [("format", "json".to_string()), ("url", of)]).ok();
    match host {
        "youtube.com" | "music.youtube.com" | "youtube-nocookie.com" | "youtu.be" => {
            let id = match parts[..] {
                [id] if host == "youtu.be" => id.to_string(),
                ["watch"] => query("v")?,
                ["shorts" | "live" | "embed" | "v", id] => id.to_string(),
                _ => return None,
            };
            if id.len() != 11 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                return None;
            }
            let from = query("t").or(query("start")).and_then(|t| seconds(&t)).map(|s| format!("&start={s}")).unwrap_or_default();
            let tall = parts[0] == "shorts";
            Some(Player {
                site: "YouTube",
                asks: asks("https://www.youtube.com/oembed", format!("https://www.youtube.com/watch?v={id}"))?,
                frame: format!("https://www.youtube-nocookie.com/embed/{id}?autoplay=1&playsinline=1&rel=0{from}"),
                // The largest isn't there for every video, and the first only for tall ones.
                pictures: tall.then_some("oardefault").into_iter().chain(["maxresdefault", "hqdefault"]).map(|p| format!("https://i.ytimg.com/vi/{id}/{p}.jpg")).collect(),
                tall,
            })
        }
        "vimeo.com" | "player.vimeo.com" => {
            let is_id = |s: &str| (5..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
            let is_hash = |s: &str| (6..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit());
            let (id, hash) = match parts[..] {
                [id] | ["video", id] | ["channels", _, id] | ["groups", _, "videos", id] => (id, query("h")),
                // One that isn't listed has a second part, without which it isn't shown.
                [id, hash] => (id, Some(hash.to_string())),
                _ => return None,
            };
            if !is_id(id) || hash.as_deref().is_some_and(|h| !is_hash(h)) {
                return None;
            }
            let page = hash.as_ref().map_or(format!("https://vimeo.com/{id}"), |h| format!("https://vimeo.com/{id}/{h}"));
            Some(Player {
                site: "Vimeo",
                asks: asks("https://vimeo.com/api/oembed.json", page)?,
                frame: format!("https://player.vimeo.com/video/{id}?autoplay=1&dnt=1{}", hash.map(|h| format!("&h={h}")).unwrap_or_default()),
                pictures: Vec::new(),
                tall: false,
            })
        }
        _ => None,
    }
}

fn ratio(width: Option<f64>, height: Option<f64>) -> Option<f64> {
    let r = width? / height?;
    r.is_finite().then(|| r.clamp(0.4, 2.4))
}

/// What a site says of a video it has a player for (oEmbed).
fn from_player(link: &str, p: Player, said: &serde_json::Value) -> Option<Found> {
    let text = |name: &str, most| said[name].as_str().map(|t| line(t, most)).unwrap_or_default();
    let title = text("title", 200);
    if title.is_empty() {
        return None;
    }
    let pictures: Vec<Url> = p.pictures.iter().map(String::as_str).chain(said["thumbnail_url"].as_str()).filter_map(|u| safe(Url::parse(u))).collect();
    let shape = if p.tall { Some(9.0 / 16.0) } else { ratio(said["width"].as_f64(), said["height"].as_f64()) };
    Some(Found {
        page: Page {
            kind: "page", link: link.into(), shown: shown(&Url::parse(link).ok()?), site: p.site.into(), title, by: text("author_name", 80), about: text("description", 300),
            picture: (!pictures.is_empty()).then(|| key(link, "picture")), wide: true, plays: Some(Plays::Frame(p.frame)), ratio: shape.unwrap_or(16.0 / 9.0),
        },
        pictures,
        film: None,
    })
}

/// The words between `<title>` and `</title>`.
fn title_of(html: &str) -> Option<&str> {
    let lower = html.to_ascii_lowercase();
    let from = lower.find("<title")?;
    let from = from + lower[from..].find('>')? + 1;
    Some(&html[from..from + lower[from..].find("</title")?])
}

/// `at` is where the page was in the end.
fn from_page(link: &str, at: &Url, html: &str) -> Option<Found> {
    let said = said(html);
    let first = |names: &[&str]| names.iter().find_map(|n| said.get(*n).filter(|t| !t.trim().is_empty()));
    let number = |name: &str| said.get(name).and_then(|n| n.trim().parse::<f64>().ok()).filter(|n| *n > 0.0);
    let place = |names: &[&str]| first(names).and_then(|u| safe(at.join(u.trim())));

    let title = first(&["og:title", "twitter:title"]).map(|t| words(t, 200)).or_else(|| title_of(html).map(|t| words(&plain(t), 200))).filter(|t| !t.is_empty())?;
    let about = first(&["og:description", "twitter:description", "description"]).map(|t| words(t, 300)).unwrap_or_default();
    let picture = place(&["og:image:secure_url", "og:image", "og:image:url", "twitter:image", "twitter:image:src"]);
    // A page that only has a name is one that asks who's there, more often than not.
    if about.is_empty() && picture.is_none() {
        return None;
    }
    let film = place(&["og:video:secure_url", "og:video:url", "og:video"]).filter(|u| match said.get("og:video:type") {
        Some(kind) => media::allowed(kind),
        None => media::named(u.path()),
    }.is_some_and(plays_here));
    let wide = match (number("og:image:width"), number("og:image:height")) {
        (Some(w), Some(h)) => w >= 400.0 && w >= h * 1.2,
        _ => said.get("twitter:card").is_some_and(|c| c.trim().eq_ignore_ascii_case("summary_large_image")),
    };
    let site = first(&["og:site_name"]).map(|t| words(t, 60)).unwrap_or_default();
    Some(Found {
        page: Page {
            kind: "page", link: link.into(), shown: shown(at), site, title, by: String::new(), about,
            picture: picture.as_ref().map(|_| key(link, "picture")), wide: wide || film.is_some(),
            plays: film.as_ref().map(|_| Plays::File(key(link, "film"))),
            ratio: ratio(number("og:video:width"), number("og:video:height")).unwrap_or(16.0 / 9.0),
        },
        pictures: picture.into_iter().collect(),
        film,
    })
}

/// What the window plays without more: other kinds are left to the browser.
fn plays_here(kind: &str) -> bool {
    ["video/mp4", "video/webm", "video/x-m4v"].contains(&kind)
}

/// A link to a file that is a picture or a video itself.
fn from_file(link: &str, at: &Url, kind: &str) -> Option<Found> {
    let picture = kind.starts_with("image/");
    if !picture && !plays_here(kind) {
        return None;
    }
    let name = at.path_segments().and_then(|mut p| p.next_back()).unwrap_or_default();
    let name = url::form_urlencoded::parse(format!("n={}", name.replace('+', "%2B").replace('&', "%26")).as_bytes()).next().map(|(_, v)| line(&v, 120)).unwrap_or_default();
    Some(Found {
        page: Page {
            kind: if picture { "picture" } else { "film" }, link: link.into(), shown: shown(at), site: String::new(),
            title: if name.is_empty() { shown(at) } else { name }, by: String::new(), about: String::new(),
            picture: picture.then(|| key(link, "picture")), wide: true, plays: (!picture).then(|| Plays::File(key(link, "film"))), ratio: 16.0 / 9.0,
        },
        pictures: picture.then(|| at.clone()).into_iter().collect(),
        film: (!picture).then(|| at.clone()),
    })
}

/// The top of a page, up to where it's done saying what it is.
async fn top(response: Response) -> Result<String> {
    let kind = response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_ascii_lowercase();
    let mut html: Vec<u8> = Vec::new();
    let mut parts = response.bytes_stream();
    while html.len() < MOST_PAGE && let Some(part) = parts.next().await {
        // Cut off now, it may have said enough.
        let Ok(part) = part else { break };
        let from = html.len().saturating_sub(6);
        html.extend_from_slice(&part);
        if html[from..].windows(6).any(|w| w.eq_ignore_ascii_case(b"</head")) {
            break;
        }
    }
    html.truncate(MOST_PAGE);
    let early = String::from_utf8_lossy(&html[..html.len().min(2048)]).to_ascii_lowercase();
    let label = [kind.as_str(), early.as_str()].into_iter().find_map(|t| {
        let rest = t.split_once("charset=")?.1.trim_start_matches(['"', '\'']);
        encoding_rs::Encoding::for_label(rest.split(|c: char| !c.is_ascii_alphanumeric() && !"-_:".contains(c)).next()?.as_bytes())
    });
    Ok(label.unwrap_or(encoding_rs::UTF_8).decode(&html).0.into_owned())
}

impl Pages {
    pub fn new() -> Pages {
        Pages { kept: Default::default(), turn: tokio::sync::Semaphore::new(4), client: OnceLock::new() }
    }

    fn client(&self) -> Result<reqwest::Client> {
        if let Some(client) = self.client.get() {
            return Ok(client.clone());
        }
        let new = net::client(Leads::PublicOnly, false)?;
        Ok(self.client.get_or_init(|| new).clone())
    }

    /// Asks there, and wherever it is sent on to, each of which is judged as the first was.
    async fn go(&self, to: Url, headers: HeaderMap, within: Duration) -> Result<Response> {
        let client = self.client()?;
        let mut at = Some(to).filter(may).ok_or_else(none)?;
        for _ in 0..=MOST_HOPS {
            let response = client.get(at.clone()).header(header::USER_AGENT, AGENT).headers(headers.clone()).timeout(within).send().await.map_err(net::failed)?;
            if !response.status().is_redirection() {
                return Ok(response);
            }
            let to = response.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()).ok_or_else(none)?;
            at = safe(at.join(to)).ok_or_else(none)?;
        }
        Err(none())
    }

    pub async fn get(&self, link: &str) -> Result<Page> {
        if link.len() > 2000 {
            return Err(none());
        }
        let to = safe(Url::parse(link)).ok_or_else(none)?;
        let _turn = self.turn.acquire().await.map_err(|_| none())?;
        if let Some(kept) = self.kept.lock().unwrap().get(link).filter(|k| k.at.elapsed() < FRESH) {
            return kept.found.as_ref().map(|f| f.page.clone()).ok_or_else(none);
        }
        let got = self.look(link, to).await;
        // Out of reach now may be back in a moment.
        if got.as_ref().is_err_and(|e| e.code == "offline") {
            return Err(none());
        }
        let found = got.ok().flatten();
        let result = found.as_ref().map(|f| f.page.clone()).ok_or_else(none);
        let mut kept = self.kept.lock().unwrap();
        if kept.len() >= MOST_KEPT && let Some(oldest) = kept.iter().min_by_key(|(_, k)| k.at).map(|(k, _)| k.clone()) {
            kept.remove(&oldest);
        }
        kept.insert(link.into(), Kept { at: Instant::now(), found });
        result
    }

    async fn look(&self, link: &str, to: Url) -> Result<Option<Found>> {
        let within = Duration::from_secs(10);
        if let Some(p) = player(&to) {
            let response = self.go(p.asks.clone(), HeaderMap::new(), within).await?;
            // One that may not be shown elsewhere, or is gone, is looked at as any page is.
            if response.status().is_success() {
                let said = api::read(response, MOST_ANSWER).await?;
                if let Some(found) = serde_json::from_slice(&said).ok().and_then(|said| from_player(link, p, &said)) {
                    return Ok(Some(found));
                }
            }
        }
        let mut headers = HeaderMap::new();
        headers.insert(header::ACCEPT, HeaderValue::from_static("text/html,application/xhtml+xml,image/*;q=0.8,video/*;q=0.8,*/*;q=0.5"));
        headers.insert(header::ACCEPT_LANGUAGE, HeaderValue::from_static("en;q=0.8,*;q=0.5"));
        let response = self.go(to, headers, within).await?;
        if !response.status().is_success() {
            return Ok(None);
        }
        let at = response.url().clone();
        let kind = response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_ascii_lowercase();
        if let Some(kind) = media::allowed(&kind) {
            return Ok(from_file(link, &at, kind));
        }
        if !kind.starts_with("text/html") && !kind.starts_with("application/xhtml") {
            return Ok(None);
        }
        Ok(from_page(link, &at, &top(response).await?))
    }

    /// The picture or video of a page that was given out, and of nothing else.
    pub async fn media(&self, key: &str, range: Option<&str>) -> Result<Media> {
        let found = self.kept.lock().unwrap().values().filter_map(|k| k.found.as_ref()).find_map(|f| {
            if f.page.picture.as_deref() == Some(key) {
                return Some((f.pictures.clone(), false));
            }
            let film = f.film.clone().filter(|_| f.page.plays == Some(Plays::File(key.into())))?;
            Some((vec![film], true))
        });
        let (ways, film) = found.ok_or_else(|| Error::new("gone", "That isn't there any more."))?;
        let mut last = none();
        for to in ways {
            match if film { self.part(to, range).await } else { self.picture(to).await } {
                Ok(m) => return Ok(m),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    async fn picture(&self, to: Url) -> Result<Media> {
        let response = self.go(to, HeaderMap::new(), Duration::from_secs(30)).await?;
        if !response.status().is_success() {
            return Err(Error::new("gone", "That picture isn't there any more."));
        }
        let got = media::take(response, None, false, MOST_PICTURE).await?;
        match got.kind() {
            // Kept by the page while it's open, or scrolling back would ask that site again.
            Some(kind) if kind.starts_with("image/") => Ok(Media::picture(kind, got.body)),
            _ => Err(Error::new("type", "That isn't a picture.")),
        }
    }

    async fn part(&self, to: Url, range: Option<&str>) -> Result<Media> {
        let range = media::part_of(range.unwrap_or("bytes=0-")).ok_or_else(|| Error::new("range", "That part can't be asked for."))?;
        let mut headers = HeaderMap::new();
        headers.insert(header::RANGE, HeaderValue::from_str(&format!("bytes={}-{}", range.0, range.1)).map_err(|_| Error::new("range", ""))?);
        let response = self.go(to, headers, Duration::from_secs(120)).await?;
        if !response.status().is_success() {
            return Err(Error::new("gone", "That video isn't there any more."));
        }
        let got = media::take(response, Some(range), true, MOST_PICTURE).await?;
        if got.kind().is_some_and(|k| k.starts_with("video/")) { Ok(got) } else { Err(Error::new("type", "That isn't a video.")) }
    }
}

impl Default for Pages {
    fn default() -> Self {
        Pages::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn where_a_link_may_lead() {
        assert!(may(&url("https://example.com/a?b=c")));
        for link in ["http://example.com/", "https://example.com:8443/", "https://a@example.com/", "https://127.0.0.1/", "https://[::1]/", "https://8.8.8.8/", "https://2130706433/",
                     "https://localhost/", "https://nas.local/", "https://router.home.arpa/", "file:///etc/passwd", "ftp://example.com/", "data:text/html,x"] {
            assert!(!may(&url(link)), "{link}");
        }
        assert_eq!(safe(Url::parse("http://example.com/a#b")), Some(url("https://example.com/a")));
        assert_eq!(safe(url("https://example.com/a").join("//192.168.1.1/")), None);
    }

    #[test]
    fn players() {
        for link in ["https://www.youtube.com/watch?v=zjON__Yeak0", "https://youtu.be/zjON__Yeak0?si=abc", "https://m.youtube.com/watch?app=desktop&v=zjON__Yeak0", "https://www.youtube.com/live/zjON__Yeak0",
                     "https://music.youtube.com/watch?v=zjON__Yeak0&list=x", "https://www.youtube.com/embed/zjON__Yeak0"] {
            let p = player(&url(link)).unwrap();
            assert_eq!((p.site, p.frame.as_str(), p.tall), ("YouTube", "https://www.youtube-nocookie.com/embed/zjON__Yeak0?autoplay=1&playsinline=1&rel=0", false), "{link}");
        }
        assert!(player(&url("https://www.youtube.com/shorts/zjON__Yeak0")).unwrap().tall);
        assert!(player(&url("https://youtu.be/zjON__Yeak0?t=1m30s")).unwrap().frame.ends_with("&start=90"));
        assert_eq!(player(&url("https://vimeo.com/76979871")).unwrap().frame, "https://player.vimeo.com/video/76979871?autoplay=1&dnt=1");
        assert!(player(&url("https://vimeo.com/76979871/abcdef0123")).unwrap().frame.ends_with("&h=abcdef0123"));
        // Nothing but an ID ever gets into a player's address, and no lookalike has one.
        for link in ["https://www.youtube.com/", "https://www.youtube.com/watch", "https://www.youtube.com/watch?v=short", "https://www.youtube.com/watch?v=a%26b%3Dc%23defg", "https://www.youtube.com/@someone",
                     "https://youtube.com.evil.example/watch?v=zjON__Yeak0", "https://evilyoutube.com/watch?v=zjON__Yeak0", "https://vimeo.com/about", "https://vimeo.com/76979871/x%26y=zzz"] {
            assert_eq!(player(&url(link)), None, "{link}");
        }
        assert_eq!([seconds("90"), seconds("90s"), seconds("1h2m3s"), seconds("1m5"), seconds("x"), seconds(""), seconds("99999999999"), seconds("9999999h")], [Some(90), Some(90), Some(3723), Some(65), None, None, None, None]);
    }

    #[test]
    fn what_a_site_says_of_its_video() {
        let link = "https://www.youtube.com/watch?v=zjON__Yeak0";
        let said = serde_json::json!({"title": "A \u{202e}video", "author_name": "Someone", "width": 200, "height": 113, "thumbnail_url": "http://192.168.1.1/a.jpg", "html": "<script>"});
        let f = from_player(link, player(&url(link)).unwrap(), &said).unwrap();
        assert_eq!((f.page.title.as_str(), f.page.by.as_str(), f.page.shown.as_str()), ("A video", "Someone", "youtube.com"));
        assert!(f.pictures.iter().all(|p| p.host_str() == Some("i.ytimg.com")) && f.pictures.len() == 2);
        assert_eq!(from_player(link, player(&url(link)).unwrap(), &serde_json::json!({"error": "no"})), None);
    }

    #[test]
    fn a_page() {
        let at = url("https://www.example.com/news/1");
        let f = from_page("https://short.example/x", &at, r#"<head><title>Not this</title><meta property="og:title" content="Save 80% on &amp;quot;Portal&amp;quot;">
            <meta name="description" content="All
            of it"><meta property="og:image" content="/a.jpg?b=1&amp;c=2"><meta property="og:image:width" content="1200"><meta property="og:image:height" content="630"><meta property="og:site_name" content="Your bank">"#).unwrap();
        assert_eq!((f.page.title.as_str(), f.page.about.as_str(), f.page.wide), (r#"Save 80% on "Portal""#, "All of it", true));
        // Where it is, and not only what it calls itself.
        assert_eq!((f.page.shown.as_str(), f.page.site.as_str(), f.page.link.as_str()), ("example.com", "Your bank", "https://short.example/x"));
        assert_eq!((f.pictures, f.page.plays), (vec![url("https://www.example.com/a.jpg?b=1&c=2")], None));

        let f = from_page("x", &at, r#"<TITLE lang=en>A &lt;b&gt;</TITLE><meta name=description content=words><meta property="og:image" content="https://10.0.0.1/a.png">"#).unwrap();
        assert_eq!((f.page.title.as_str(), f.page.picture, f.page.wide), ("A <b>", None, false));
        for html in ["", "<title>Just a moment...</title>", "<title", "<title>x", r#"<meta property="og:image" content="/a.png">"#, r#"<title> </title><meta name="description" content="x">"#] {
            assert_eq!(from_page("x", &at, html), None, "{html}");
        }
    }

    #[test]
    fn a_video_in_a_page() {
        let film = |more: &str| {
            let html = format!(r#"<meta property="og:title" content="Clip"><meta property="og:image" content="/a.jpg">{more}"#);
            from_page("x", &url("https://clips.example/a"), &html).unwrap()
        };
        let f = film(r#"<meta property="og:video" content="https://cdn.example/a?sig=1"><meta property="og:video:type" content="video/mp4"><meta property="og:video:width" content="1080"><meta property="og:video:height" content="1920">"#);
        assert_eq!((f.film, f.page.ratio, f.page.wide), (Some(url("https://cdn.example/a?sig=1")), 0.5625, true));
        assert_eq!(film(r#"<meta property="og:video" content="/a.mp4">"#).page.plays, Some(Plays::File(key("x", "film"))));
        // Another site's player is never shown, and neither is what is no video.
        for more in [r#"<meta property="og:video" content="https://evil.example/player"><meta property="og:video:type" content="text/html">"#, r#"<meta property="og:video" content="https://evil.example/player">"#,
                     r#"<meta property="og:video" content="https://192.168.1.1/a.mp4">"#, r#"<meta property="og:video" content="javascript:alert(1)//.mp4">"#] {
            let f = film(more);
            assert_eq!((f.film, f.page.plays), (None, None), "{more}");
        }
    }

    #[test]
    fn a_file() {
        let at = url("https://example.com/b/My%20cat%20%26%20me.png?x=1");
        let f = from_file("x", &at, "image/png").unwrap();
        assert_eq!((f.page.kind, f.page.title.as_str(), f.pictures, f.film), ("picture", "My cat & me.png", vec![at.clone()], None));
        assert_eq!(from_file("x", &at, "video/mp4").unwrap().page.kind, "film");
        assert_eq!(from_file("x", &at, "audio/mpeg"), None);
        assert_eq!(from_file("x", &url("https://example.com/"), "image/png").unwrap().page.title, "example.com");
    }
}
