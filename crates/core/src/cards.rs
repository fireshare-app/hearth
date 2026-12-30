//! What a link to another Fireshare server is of, from the preview its page has for anyone.
//!
//! Someone in a room chose where this goes, so it goes there as a stranger: without a token,
//! only over HTTPS, only to the internet, and only to addresses that look like a clip's.
use crate::address::Address;
use crate::api::{self, Api};
use crate::media::{self, Media};
use crate::{Error, Result, net};
use reqwest::{Method, StatusCode};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use url::Url;

/// A page with a preview is some 4 KB.
const MOST: usize = 256 * 1024;
const MOST_KEPT: usize = 200;
const FRESH: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Card {
    pub kind: &'static str,
    pub id: String,
    pub title: String,
    pub about: String,
    /// What that server calls itself. Anyone can call theirs anything: `shown` is where it is.
    pub site: String,
    pub shown: String,
    pub origin: String,
    /// The link again, with nothing in it but what it takes to open it.
    pub link: String,
    /// What to ask `picture` for.
    pub picture: String,
}

struct Kept {
    at: Instant,
    /// None: there was no card to be had.
    card: Option<(Card, Api, String)>,
}

pub struct Cards {
    kept: Mutex<HashMap<String, Kept>>,
    turn: tokio::sync::Semaphore,
}

fn none() -> Error {
    Error::new("no_card", "That link has no preview.")
}

/// A link to one clip or picture: its server, and the page there that has the preview.
#[derive(Debug, PartialEq)]
struct Target {
    server: Address,
    page: String,
    /// The clip's own, which a link that expires (/s/…) doesn't say.
    id: Option<String>,
}

fn is_id(s: &str) -> bool {
    (6..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn target(link: &str) -> Option<Target> {
    if link.len() > 500 {
        return None;
    }
    let url = Url::parse(link).ok()?;
    let mut parts = url.path().trim_matches('/').split('/');
    let (Some(what), Some(id), None) = (parts.next(), parts.next(), parts.next()) else { return None };
    if !is_id(id) || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let page = match what {
        "w" | "watch" => "w",
        "i" | "image" => "i",
        "s" => "s",
        _ => return None,
    };
    let server = Address::parse(&url[..url::Position::BeforePath]).ok()?;
    Some(Target { server, page: format!("/{page}/{id}"), id: (page != "s").then(|| id.to_string()) })
}

/// `&amp;` and the like, as text.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let said = end.and_then(|end| {
            let name = &rest[1..end];
            match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) { Some(hex) => u32::from_str_radix(hex, 16), None => number.parse() };
                    char::from_u32(code.ok()?)
                }
            }
        });
        match (said, end) {
            (Some(c), Some(end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// The attributes of one tag, from after its name to its end.
fn attributes(tag: &str) -> (HashMap<String, String>, usize) {
    let b = tag.as_bytes();
    let mut found = HashMap::new();
    let mut i = 0;
    while i < b.len() && b[i] != b'>' {
        if b[i].is_ascii_whitespace() || b[i] == b'/' || b[i] == b'=' {
            i += 1;
            continue;
        }
        let from = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'>' | b'/') {
            i += 1;
        }
        let name = tag[from..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if b.get(i) != Some(&b'=') {
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let quote = b.get(i).copied().filter(|q| matches!(q, b'"' | b'\''));
        let from = i + usize::from(quote.is_some());
        i = from;
        while i < b.len() && match quote { Some(q) => b[i] != q, None => !b[i].is_ascii_whitespace() && b[i] != b'>' } {
            i += 1;
        }
        found.entry(name).or_insert_with(|| plain(&tag[from.min(i)..i]));
        i += usize::from(quote.is_some() && i < b.len());
    }
    (found, i)
}

/// What a page says of itself for previews: the first of each.
pub(crate) fn said(page: &str) -> HashMap<String, String> {
    let lower = page.to_ascii_lowercase();
    let mut found = HashMap::new();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<meta") {
        let from = at + i + 5;
        let (mut tag, end) = attributes(&page[from..]);
        at = from + end;
        if let (Some(name), Some(content)) = (tag.remove("property").or(tag.remove("name")), tag.remove("content")) {
            found.entry(name.to_ascii_lowercase()).or_insert(content);
        }
    }
    found
}

/// On one line, and without what would turn the text around it about.
pub(crate) fn line(text: &str, most: usize) -> String {
    let odd = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let clean: String = text.chars().filter(|c| !odd(*c)).map(|c| if c.is_control() { ' ' } else { c }).collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

/// The card, and where on that server its picture is. Only a Fireshare page has one that is
/// kept where Fireshare keeps them.
fn card(target: &Target, page: &str) -> Option<(Card, String)> {
    let said = said(page);
    let picture = Url::parse(said.get("og:image")?).ok()?;
    let mut parts = picture.path().strip_prefix("/_content/derived/")?.split('/');
    let (Some(id), Some(file), None) = (parts.next(), parts.next(), parts.next()) else { return None };
    if !is_id(id) || target.id.as_deref().is_some_and(|t| t != id) || !["poster.jpg", "custom_poster.webp", "thumbnail.webp"].contains(&file) {
        return None;
    }
    let share = picture.query_pairs().find(|(k, v)| k == "share" && is_id(v)).map(|(_, v)| format!("?share={v}"));
    let title = line(said.get("og:title")?, 200);
    let origin = target.server.origin();
    let link = format!("{origin}{}", target.page);
    let card = Card {
        kind: if said.get("og:type").is_some_and(|t| t.starts_with("video")) { "video" } else { "image" },
        id: id.into(),
        title: if title.is_empty() { "Untitled".into() } else { title },
        about: said.get("og:description").map(|t| line(t, 300)).unwrap_or_default(),
        site: said.get("og:site_name").map(|t| line(t, 60)).unwrap_or_default(),
        shown: target.server.shown(),
        picture: Sha256::digest(link.as_bytes()).iter().map(|b| format!("{b:02x}")).collect(),
        origin,
        link,
    };
    Some((card, format!("/_content/derived/{id}/{file}{}", share.unwrap_or_default())))
}

impl Cards {
    pub fn new() -> Cards {
        Cards { kept: Default::default(), turn: tokio::sync::Semaphore::new(4) }
    }

    fn kept(&self, link: &str) -> Option<Result<Card>> {
        let kept = self.kept.lock().unwrap();
        let k = kept.get(link).filter(|k| k.at.elapsed() < FRESH)?;
        Some(k.card.as_ref().map(|c| c.0.clone()).ok_or_else(none))
    }

    /// `known` are the servers someone signed in to: those may also be at home.
    pub async fn get(&self, link: &str, known: &[Address]) -> Result<Card> {
        let target = target(link).ok_or_else(none)?;
        let link = format!("{}{}", target.server.origin(), target.page);
        // One at a time for the same link, too: the second finds what the first got.
        let _turn = self.turn.acquire().await.map_err(|_| none())?;
        if let Some(kept) = self.kept(&link) {
            return kept;
        }
        let api = if known.contains(&target.server) { Api::new(target.server.clone())? } else { Api::stranger(target.server.clone())? };
        let got = look(&api, &target).await;
        // Out of reach now may be back in a moment.
        if got.as_ref().is_err_and(|e| e.code == "offline") {
            return Err(none());
        }
        let found = got.ok().flatten();
        let result = found.as_ref().map(|f| f.0.clone()).ok_or_else(none);
        let mut kept = self.kept.lock().unwrap();
        if kept.len() >= MOST_KEPT && let Some(oldest) = kept.iter().min_by_key(|(_, k)| k.at).map(|(k, _)| k.clone()) {
            kept.remove(&oldest);
        }
        kept.insert(link, Kept { at: Instant::now(), card: found.map(|(card, picture)| (card, api, picture)) });
        result
    }

    /// The picture of a card that was given out, and of nothing else.
    pub async fn picture(&self, key: &str) -> Result<Media> {
        let found = self.kept.lock().unwrap().values().filter_map(|k| k.card.as_ref()).find(|(c, ..)| c.picture == key).map(|(_, api, path)| (api.clone(), path.clone()));
        let (api, path) = found.ok_or_else(|| Error::new("gone", "That picture isn't there any more."))?;
        let got = media::open_to_all(&api, &path).await?;
        match got.kind() {
            // Kept by the page while it's open, or scrolling back would ask that server again.
            Some(kind) if kind.starts_with("image/") => Ok(Media::picture(kind, got.body)),
            _ => Err(Error::new("type", "That isn't a picture.")),
        }
    }
}

impl Default for Cards {
    fn default() -> Self {
        Cards::new()
    }
}

async fn look(api: &Api, target: &Target) -> Result<Option<(Card, String)>> {
    let response = api.request(Method::GET, &target.page, None)?.timeout(Duration::from_secs(10)).send().await.map_err(net::failed)?;
    let html = response.headers().get(http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("text/html"));
    if response.status() != StatusCode::OK || !html {
        return Ok(None);
    }
    let page = api::read(response, MOST).await?;
    Ok(card(target, &String::from_utf8_lossy(&page)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "909275dbac7eb145347fa59ef9074e3c";

    fn page(id: &str) -> String {
        format!(r#"<!DOCTYPE html><html><head><meta charset="UTF-8">
            <meta property="og:type" content="video" data-react-helmet="true">
            <meta property="og:image" content="https://cdn.example/_content/derived/{id}/poster.jpg" data-react-helmet="true">
            <meta property="og:site_name" content="Ana&#39;s clips">
            <META content='1 > 0 &amp; "ace" &lt;3' property=og:title />
            <meta property="og:title" content="a second one">
            <meta property="og:description" content="Posted by Ana — line
              two&#x202e;"></head></html>"#)
    }

    #[test]
    fn links_to_clips() {
        for (link, page) in [("w", "/w/"), ("watch", "/w/"), ("i", "/i/"), ("image", "/i/")] {
            let t = target(&format!("https://clips.example.com/{link}/{ID}?t=5#x")).unwrap();
            assert_eq!((t.server.origin().as_str(), t.page), ("https://clips.example.com", format!("{page}{ID}")));
        }
        assert_eq!(target("https://clips.example.com/s/abc-DEF_123").unwrap().id, None);
        for link in ["https://clips.example.com/", "https://clips.example.com/w/", "https://clips.example.com/w/a/b", "https://clips.example.com/api/videos",
                     "https://clips.example.com/w/..%2f..%2fapi", "https://a@clips.example.com/w/abcdefgh", "http://clips.example.com/w/abcdefgh", "file:///w/abcdefgh", "x"] {
            assert_eq!(target(link), None, "{link}");
        }
    }

    #[test]
    fn a_card_from_a_page() {
        let t = target(&format!("https://clips.example.com/watch/{ID}")).unwrap();
        let (c, picture) = card(&t, &page(ID)).unwrap();
        assert_eq!((c.kind, c.title.as_str(), c.about.as_str(), c.site.as_str()), ("video", r#"1 > 0 & "ace" <3"#, "Posted by Ana — line two", "Ana's clips"));
        assert_eq!((c.shown.as_str(), c.link), ("clips.example.com", format!("https://clips.example.com/w/{ID}")));
        // From the server the link goes to, whatever host the page names.
        assert_eq!(picture, format!("/_content/derived/{ID}/poster.jpg"));
    }

    #[test]
    fn only_fireshares_pages_have_one() {
        let t = target(&format!("https://clips.example.com/w/{ID}")).unwrap();
        assert_eq!(card(&t, &page("another-clip")), None);
        for image in ["https://x.example/logo.png", "https://x.example/_content/derived/../../api/app/me", "https://x.example/_content/video/a.mp4", "nonsense"] {
            assert_eq!(card(&t, &format!(r#"<meta property="og:title" content="x"><meta property="og:image" content="{image}">"#)), None, "{image}");
        }
        // Cut off anywhere, it is no card or a shorter one, and never a crash.
        let whole = page(ID);
        for i in (0..whole.len()).filter(|i| whole.is_char_boundary(*i)) {
            let _ = card(&t, &whole[..i]);
        }
        assert_eq!(plain("&&amp;&#0;&#xD800;&nope;é&"), "&&\0&#xD800;&nope;é&");
    }
}
