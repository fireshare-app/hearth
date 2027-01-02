//! Calls to a server's API.
use crate::address::Address;
use crate::net::{self, Leads};
use crate::{Error, Result};
use futures_util::StreamExt;
use reqwest::{Method, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The newest version of the server's app API this app knows, and the oldest it still works with.
/// Something new a server can do is no version of its own: it's in `features`, and what isn't there
/// is left out. API goes up along with the server's API_VERSION, OLDEST once older ones are given up.
const API: u64 = 1;
const OLDEST: u64 = 1;
/// The most an answer may be. A library of ten thousand clips is some 15 MB.
const MOST: usize = 48 * 1024 * 1024;

/// What a server says of itself before anyone signs in.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub name: String,
    /// "on", or "unset" where its owner hasn't turned rooms on. One that is "off" is an error.
    pub hearth: String,
    pub voice: bool,
    /// Whether someone without an invite can create an account: "off", "approval" (an
    /// administrator lets them in) or "open". Empty for a server from before it could.
    #[serde(default)]
    pub signup: String,
    #[serde(default)]
    pub picture: Option<String>,
}

/// Whether an app and a server, each good for a range of versions, have one in common. If not,
/// it's the older of the two that has to be updated.
fn agree((oldest, newest): (u64, u64), (servers_oldest, servers_newest): (u64, u64)) -> Result<()> {
    if newest < servers_oldest {
        return Err(Error::new("old_app", "This server needs a newer version of Hearth. Update the app to use it."));
    }
    if servers_newest < oldest {
        return Err(Error::new("old_server", "This server's Fireshare is too old for this version of Hearth. Its owner has to update it."));
    }
    Ok(())
}

/// The picture a server has for itself, as the interface may show it: small, and nothing but WebP.
fn is_picture(text: &str) -> bool {
    text.len() <= 128 * 1024 && text.strip_prefix("data:image/webp;base64,")
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)))
}

#[derive(Clone)]
pub struct Api {
    pub address: Address,
    http: reqwest::Client,
    /// For its bucket, at home and on the internet. A video comes in many parts, and a
    /// connection made again for each would have it stop and start.
    buckets: Arc<[OnceLock<reqwest::Client>; 2]>,
    /// Someone else's link led here, so nothing it says may lead into the network the app is in.
    pub(crate) stranger: bool,
}

/// How a sign-in went. The token is for the store, and never for the interface.
pub enum SignIn {
    Done { token: String, me: Value },
    NeedsCode { step: String },
}

/// How creating an account went: signed in to it, or waiting for an administrator to approve it.
/// The claim signs in once they have. It is for the store, like a token.
pub enum SignUp {
    Done(SignIn),
    Waiting { claim: String },
}

/// What became of a wait.
pub enum Waited {
    Still,
    Done(SignIn),
    /// Approved, and to be signed in to with the password: it changed, or two-factor is on.
    Password,
    /// Turned down, or too long ago. In the server's words.
    Over(String),
}

impl Api {
    pub fn new(address: Address) -> Result<Api> {
        Ok(Api { http: net::client(Leads::to(&address), true)?, address, buckets: Default::default(), stranger: false })
    }

    /// For a server nobody signed in to: on the internet, and with HTTPS.
    pub fn stranger(address: Address) -> Result<Api> {
        if address.is_private() || address.is_number() || !address.is_encrypted() {
            return Err(Error::new("address", "The app doesn't look there by itself."));
        }
        Ok(Api { http: net::client(Leads::PublicOnly, false)?, address, buckets: Default::default(), stranger: true })
    }

    /// A client without this server's token and cookies, for where `net::elsewhere` allowed.
    pub fn bucket(&self, leads: Leads) -> Result<reqwest::Client> {
        let kept = &self.buckets[usize::from(leads == Leads::PublicOnly)];
        if let Some(client) = kept.get() {
            return Ok(client.clone());
        }
        let new = net::client(leads, false)?;
        Ok(kept.get_or_init(|| new).clone())
    }

    pub fn request(&self, method: Method, path: &str, token: Option<&str>) -> Result<reqwest::RequestBuilder> {
        let mut r = self.http.request(method, self.address.join(path)?);
        if let Some(token) = token {
            let mut value = http::HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| crate::store::signed_out())?;
            value.set_sensitive(true);
            r = r.header(http::header::AUTHORIZATION, value);
        }
        Ok(r)
    }

    async fn call(&self, method: Method, path: &str, token: Option<&str>, query: &[(String, String)], body: Option<&Value>) -> Result<Value> {
        let mut r = self.request(method, path, token)?.query(query).timeout(Duration::from_secs(60));
        if let Some(body) = body {
            r = r.json(body);
        }
        answer(r.send().await.map_err(net::failed)?).await
    }

    pub async fn info(&self) -> Result<Info> {
        let not = || Error::new("not_fireshare", "There's no Fireshare server there, or it's too old for the app. Its owner may need to update it.");
        let found = match self.call(Method::GET, "/api/app/info", None, &[], None).await {
            Ok(v) => v,
            Err(e) if e.code == "offline" || e.code == "certificate" || e.code == "moved" => return Err(e),
            Err(_) => return Err(not()),
        };
        if found["fireshare"] != true {
            return Err(not());
        }
        let newest = found["api"].as_u64().ok_or_else(not)?;
        // One that doesn't say works with no older app than itself.
        agree((OLDEST, API), (found["api_oldest"].as_u64().unwrap_or(newest), newest))?;
        let mut info: Info = serde_json::from_value(found).map_err(|_| not())?;
        if info.hearth == "off" {
            return Err(Error::new("hearth_off", "Hearth is turned off on this server. Its owner can turn it on."));
        }
        if !["off", "approval", "open"].contains(&info.signup.as_str()) {
            info.signup.clear();
        }
        info.name = info.name.chars().filter(|c| !c.is_control()).take(80).collect();
        info.picture = info.picture.filter(|p| is_picture(p));
        Ok(info)
    }

    pub async fn sign_in(&self, username: &str, password: &str, device: &str) -> Result<SignIn> {
        let body = json!({"username": username, "password": password, "device": device});
        signed_in(self.call(Method::POST, "/api/app/login", None, &[], Some(&body)).await?)
    }

    pub async fn sign_in_code(&self, step: &str, code: &str, device: &str) -> Result<SignIn> {
        let body = json!({"step": step, "code": code, "device": device});
        signed_in(self.call(Method::POST, "/api/app/login/mfa", None, &[], Some(&body)).await?)
    }

    pub async fn look(&self, code: &str) -> Result<Value> {
        self.call(Method::POST, "/api/app/invite/look", None, &[], Some(&json!({"code": code}))).await
    }

    pub async fn accept(&self, code: &str, username: &str, password: &str, name: &str, device: &str) -> Result<SignIn> {
        let body = json!({"code": code, "username": username, "password": password, "display_name": name, "device": device});
        signed_in(self.call(Method::POST, "/api/app/invite/accept", None, &[], Some(&body)).await?)
    }

    pub async fn sign_up(&self, username: &str, password: &str, name: &str, device: &str) -> Result<SignUp> {
        let body = json!({"username": username, "password": password, "display_name": name, "device": device});
        let v = self.call(Method::POST, "/api/app/signup", None, &[], Some(&body)).await?;
        if v["waiting"] != true {
            return Ok(SignUp::Done(signed_in(v)?));
        }
        let claim = v["claim"].as_str().filter(|c| secret(c, "fsw_")).ok_or_else(odd)?;
        Ok(SignUp::Waiting { claim: claim.into() })
    }

    /// Whether an administrator has answered.
    pub async fn waited(&self, claim: &str, device: &str) -> Result<Waited> {
        match self.call(Method::POST, "/api/app/signup/check", None, &[], Some(&json!({"claim": claim, "device": device}))).await {
            Ok(v) if v["waiting"] == true => Ok(Waited::Still),
            Ok(v) if v["sign_in"] == true => Ok(Waited::Password),
            Ok(v) => Ok(Waited::Done(signed_in(v)?)),
            // Only when the server says so: a proxy has a 404 of its own, and so does a server
            // with Hearth turned off for a while.
            Err(e) if e.detail.as_ref().is_some_and(|d| d["over"] == true) => Ok(Waited::Over(e.text)),
            Err(e) => Err(e),
        }
    }

    pub async fn sign_out(&self, token: &str) -> Result<()> {
        self.call(Method::POST, "/api/app/logout", Some(token), &[], None).await.map(|_| ())
    }

    /// Whatever else the interface asks a server for.
    pub async fn ask(&self, token: &str, method: &str, path: &str, query: &[(String, String)], body: Option<&Value>) -> Result<Value> {
        let method = match method {
            "GET" => Method::GET,
            "POST" => Method::POST,
            "PUT" => Method::PUT,
            "DELETE" => Method::DELETE,
            _ => return Err(Error::new("path", "The app can't do that.")),
        };
        if !may_ask(&method, path) {
            return Err(Error::new("path", "The app can't do that."));
        }
        self.call(method, path, Some(token), query, body).await
    }

    /// About private messages, which the interface doesn't ask itself.
    pub async fn private(&self, token: &str, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        self.call(Method::from_bytes(method.as_bytes()).unwrap_or_default(), path, Some(token), &[], body).await
    }

    /// One part of an encrypted file for a private message, from `offset` on. `count` hears how
    /// much went.
    pub async fn put_part(&self, token: &str, file: &str, offset: u64, part: Vec<u8>, count: impl Fn(u64) + Send + 'static) -> Result<Value> {
        let length = part.len();
        let pieces = futures_util::stream::iter((0..length).step_by(64 * 1024).map(move |at| {
            let piece = part[at..length.min(at + 64 * 1024)].to_vec();
            count(piece.len() as u64);
            Ok::<_, std::io::Error>(piece)
        }));
        let request = self.request(Method::PUT, &format!("/api/private/files/{file}/data"), Some(token))?.query(&[("offset", offset)])
            .header(http::header::CONTENT_LENGTH, length).body(reqwest::Body::wrap_stream(pieces)).timeout(Duration::from_secs(1800));
        answer(request.send().await.map_err(net::failed)?).await
    }

    /// The next part of one, and how large all of it is. The part comes as it comes.
    pub async fn get_part(&self, token: &str, file: &str, offset: u64) -> Result<(Response, Option<u64>)> {
        let request = self.request(Method::GET, &format!("/api/private/files/{file}/data"), Some(token))?.query(&[("offset", offset)]).timeout(Duration::from_secs(1800));
        let response = request.send().await.map_err(net::failed)?;
        if !response.status().is_success() {
            return Err(answer(response).await.err().unwrap_or_else(|| Error::new("server", "The server had a problem.")));
        }
        let size = response.headers().get("x-file-size").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
        Ok((response, size))
    }

    /// Leave to send a screen into a room: which way it goes, and the token for sending it over
    /// the server, which stays here.
    pub async fn share(&self, token: &str, room: u64) -> Result<Value> {
        self.call(Method::POST, &format!("/api/rooms/{room}/share"), Some(token), &[], Some(&json!({"direct": true, "says": true}))).await
    }
}

/// The interface gets no answer that has a device's token or a share's in it.
fn may_ask(method: &Method, path: &str) -> bool {
    // What is about private messages the core does itself (private).
    let kept = ["/api/app/login", "/api/app/logout", "/api/app/invite/", "/api/app/signup", "/api/private"];
    // The same path in other clothes (a doubled slash, an escape) is not a path the app uses.
    path.starts_with("/api/") && !path.contains("//") && !path.contains('%')
        && !kept.iter().any(|k| path.starts_with(k))
        && !(method == Method::POST && path.starts_with("/api/rooms/") && path.trim_end_matches('/').ends_with("/share"))
}

fn odd() -> Error {
    Error::new("server", "The server answered with something the app doesn't understand.")
}

fn secret(text: &str, prefix: &str) -> bool {
    text.starts_with(prefix) && text.len() < 200 && text.bytes().all(|b| b.is_ascii_graphic())
}

fn signed_in(v: Value) -> Result<SignIn> {
    let bad = odd;
    if v["mfa_required"] == true {
        return Ok(SignIn::NeedsCode { step: v["step"].as_str().ok_or_else(bad)?.into() });
    }
    let token = v["token"].as_str().filter(|t| secret(t, "fsd_")).ok_or_else(bad)?;
    if !v["me"]["username"].is_string() {
        return Err(bad());
    }
    Ok(SignIn::Done { token: token.into(), me: v["me"].clone() })
}

/// All of a body, unless it is more than `most`.
pub async fn read(response: Response, most: usize) -> Result<Vec<u8>> {
    let big = || Error::new("server", "The server's answer was too large.");
    if response.content_length().is_some_and(|n| n > most as u64) {
        return Err(big());
    }
    let mut out = Vec::new();
    let mut parts = response.bytes_stream();
    while let Some(part) = parts.next().await {
        let part = part.map_err(net::failed)?;
        if out.len() + part.len() > most {
            return Err(big());
        }
        out.extend_from_slice(&part);
    }
    Ok(out)
}

/// The JSON of a good answer, or what went wrong in the server's words.
pub async fn answer(response: Response) -> Result<Value> {
    let status = response.status();
    if status.is_redirection() {
        return Err(moved(&response));
    }
    let kind = response.headers().get(http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let body = read(response, if status.is_success() { MOST } else { 256 * 1024 }).await?;
    let value: Option<Value> = if kind.contains("json") { serde_json::from_slice(&body).ok() } else { None };
    if status.is_success() {
        return Ok(value.unwrap_or(Value::Null));
    }
    let value = value.unwrap_or(Value::Null);
    // What comments and moments say is in `message`.
    let said = value["error"].as_str().or(value["message"].as_str()).map(str::to_string)
        .or_else(|| (kind.starts_with("text/plain") || kind.starts_with("text/html")).then(|| String::from_utf8_lossy(&body).trim().to_string()))
        .filter(|t| !t.is_empty() && t.len() <= 400 && !t.contains('<'));
    let code = match status {
        StatusCode::UNAUTHORIZED if value["signed_out"] == true => "signed_out",
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => "refused",
        StatusCode::NOT_FOUND => "gone",
        StatusCode::CONFLICT => "conflict",
        StatusCode::TOO_MANY_REQUESTS => "wait",
        // What a proxy says while the server behind it restarts.
        s if (502..=504).contains(&s.as_u16()) => "offline",
        s if s.is_client_error() => "invalid",
        _ => "server",
    };
    let text = said.unwrap_or_else(|| match status.as_u16() {
        401 | 403 => "You can't do that on this server.".into(),
        404 => "That's gone, or it was never there.".into(),
        413 => "That's too large for this server.".into(),
        429 => "Too many requests. Wait a moment.".into(),
        502..=504 => "The server isn't answering right now. Try again in a minute.".into(),
        n => format!("The server had a problem (error {n})."),
    });
    Err(Error { code, text, detail: value.is_object().then_some(value) })
}

fn moved(response: &Response) -> Error {
    let to = response.headers().get(http::header::LOCATION).and_then(|v| v.to_str().ok()).and_then(|l| response.url().join(l).ok());
    match to.and_then(|u| Address::parse(u.as_str()).ok()) {
        Some(a) if !a.is_same_place(response.url()) => Error::new("moved", format!("This server is at {} now. Use that address.", a.shown())),
        _ => Error::new("server", "The server sent the app in a circle. Something in front of it may need a sign-in of its own."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_interface_may_ask() {
        for path in ["/api/videos", "/api/app/me", "/api/app/invites", "/api/app/sessions/3", "/api/rooms/2/voice", "/api/rooms/2/watch"] {
            assert!(may_ask(&Method::POST, path), "{path}");
        }
        for path in ["/api/app/login", "/api/app/login/mfa", "/api/app/logout", "/api/app/invite/accept", "/api/app/signup", "/api/app/signup/check", "/api/rooms/2/share", "/api/rooms/2/share/", "/api/private", "/api/private/device",
                     "/api//app/login", "/api/app/log%69n", "/login", "/_hearth/", "/_voice/rtc"] {
            assert!(!may_ask(&Method::POST, path), "{path}");
        }
    }

    #[test]
    fn the_older_one_has_to_be_updated() {
        let who = |app, server| agree(app, server).err().map(|e| e.code);
        for (app, server) in [((1, 1), (1, 1)), ((1, 1), (1, 3)), ((1, 3), (1, 1)), ((2, 3), (3, 5)), ((3, 5), (2, 3))] {
            assert_eq!(who(app, server), None, "{app:?} {server:?}");
        }
        assert_eq!(who((1, 1), (2, 3)), Some("old_app"));
        assert_eq!(who((2, 3), (1, 1)), Some("old_server"));
    }

    #[test]
    fn a_sign_in_must_look_like_one() {
        assert!(signed_in(json!({"token": "x", "me": {"username": "a"}})).is_err());
        assert!(signed_in(json!({"token": "fsd_a\nb", "me": {"username": "a"}})).is_err());
        assert!(signed_in(json!({"token": "fsd_ab"})).is_err());
        assert!(signed_in(json!({"token": "fsd_ab", "me": {"username": "a"}})).is_ok());
    }
}
