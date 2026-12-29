//! Newer versions of the app itself. A list beside each release (latest.json, as Tauri's own
//! updater has it) says which version is the newest and where its installer is.
//!
//! What is downloaded is a program that gets run, so it doesn't matter who answers for that
//! address: an installer has to be signed with the owner's key, whose public half is in the
//! app (update.pub), and the signature has to be of the version it's said to be. Otherwise an
//! older one, with a hole that was closed since, could be passed off as new.
use crate::app::Emit;
use crate::{Error, Result, api, net};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use futures_util::StreamExt;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const LIST: &str = "https://github.com/fireshare-app/fireshare-desktop/releases/latest/download/latest.json";
/// Empty until the owner has made one: then the app says which version it is, and no more.
const KEY: &str = include_str!("../update.pub");
const PLATFORM: &str = "windows-x86_64";
const LARGEST: usize = 300 * 1024 * 1024;
/// How often an app that is left running looks.
pub const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Deserialize)]
struct Listed { version: String, #[serde(default)] notes: String, platforms: std::collections::HashMap<String, Place> }
#[derive(Deserialize, Clone)]
struct Place { url: String, signature: String }

#[derive(Clone)]
struct Found { version: String, notes: String, place: Place }

/// An installer that is here and was checked.
#[derive(Serialize, Deserialize, Clone)]
struct Waiting { version: String, signature: String, #[serde(default)] notes: String, #[serde(default)] tried: bool }

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Is { Unknown, Looking, Newest, Found, Fetching, Ready }

struct Now { is: Is, found: Option<Found>, error: Option<Error>, have: u64, size: u64 }

pub struct Updates {
    list: String,
    key: Option<PublicKey>,
    version: String,
    folder: PathBuf,
    now: Mutex<Now>,
    one: tokio::sync::Mutex<()>,
    emit: Emit,
}

/// "1.2.3", and nothing after it.
fn number(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.').map(|p| p.parse::<u64>().ok());
    let number = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(number)
}

/// Both halves of a key, and signatures, come from Tauri as Base64 of what minisign writes.
fn unwrapped(text: &str) -> Option<String> {
    String::from_utf8(BASE64_STANDARD.decode(text.trim()).ok()?).ok()
}

fn key(text: &str) -> Option<PublicKey> {
    PublicKey::decode(&unwrapped(text)?).ok()
}

fn unsigned() -> Error {
    Error::new("update", "The download isn't a version of Fireshare its makers signed, so it wasn't kept.")
}

fn check(key: &PublicKey, version: &str, signature: &str, installer: &[u8]) -> Result<()> {
    let signature = Signature::decode(&unwrapped(signature).ok_or_else(unsigned)?).map_err(|_| unsigned())?;
    key.verify(installer, &signature, false).map_err(|_| unsigned())?;
    // Signed along with it: "timestamp:… file:Fireshare_1.2.3_x64-setup.exe".
    let file = signature.trusted_comment().split('\t').find_map(|p| p.strip_prefix("file:")).unwrap_or_default().to_string();
    if file == file_name(version) { Ok(()) } else { Err(unsigned()) }
}

fn file_name(version: &str) -> String {
    format!("Fireshare_{}_x64-setup.exe", version.trim_start_matches('v'))
}

/// Follows redirects itself, each of which has to be to HTTPS.
async fn open(url: &str) -> Result<reqwest::Response> {
    let lost = || Error::new("update", "There's nothing to be found about newer versions right now. Try again later.");
    let safe = |u: &url::Url| u.scheme() == "https" || (cfg!(debug_assertions) && u.host_str() == Some("127.0.0.1"));
    let mut at: url::Url = url.parse().ok().filter(safe).ok_or_else(lost)?;
    let client = net::client(net::Leads::Anywhere, false)?;
    for _ in 0..6 {
        let r = client.get(at.clone()).send().await.map_err(|_| Error::new("offline", "Couldn't look for updates. Check your internet connection."))?;
        if r.status().is_success() {
            return Ok(r);
        }
        let to = r.headers().get(http::header::LOCATION).and_then(|v| v.to_str().ok()).and_then(|l| at.join(l).ok());
        at = to.filter(|t| r.status().is_redirection() && safe(t)).ok_or_else(lost)?;
    }
    Err(lost())
}

impl Updates {
    pub fn new(data: &Path, emit: Emit) -> Updates {
        // To try it out with a list and a key of one's own. Not in a release.
        let own = |name: &str| if cfg!(debug_assertions) { std::env::var(name).ok() } else { None };
        Updates::from(&own("FIRESHARE_UPDATE_LIST").unwrap_or_else(|| LIST.into()), &own("FIRESHARE_UPDATE_KEY").unwrap_or_else(|| KEY.into()), env!("CARGO_PKG_VERSION"), data, emit)
    }

    fn from(list: &str, public: &str, version: &str, data: &Path, emit: Emit) -> Updates {
        let updates = Updates {
            list: list.into(), key: key(public), version: version.into(), folder: data.join("update"),
            now: Mutex::new(Now { is: Is::Unknown, found: None, error: None, have: 0, size: 0 }), one: Default::default(), emit,
        };
        if updates.waiting().is_some() {
            updates.now.lock().unwrap().is = Is::Ready;
        } else {
            // It was installed, or never finished.
            let _ = std::fs::remove_dir_all(&updates.folder);
        }
        updates
    }

    fn waiting(&self) -> Option<Waiting> {
        let waiting: Waiting = serde_json::from_slice(&std::fs::read(self.folder.join("waiting.json")).ok()?).ok()?;
        (self.key.is_some() && self.is_newer(&waiting.version) && self.folder.join(file_name(&waiting.version)).is_file()).then_some(waiting)
    }

    fn is_newer(&self, version: &str) -> bool {
        number(version).zip(number(&self.version)).is_some_and(|(new, ours)| new > ours)
    }

    fn keep(&self, waiting: &Waiting) -> Result<()> {
        std::fs::write(self.folder.join("waiting.json"), serde_json::to_vec(waiting).unwrap_or_default()).map_err(disk)
    }

    pub fn state(&self) -> Value {
        let waiting = self.waiting();
        let now = self.now.lock().unwrap();
        let (new, notes) = match (&now.found, &waiting) {
            (Some(f), _) => (Some(&f.version), Some(&f.notes)),
            (None, Some(w)) => (Some(&w.version), Some(&w.notes)),
            _ => (None, None),
        };
        json!({"version": self.version, "able": self.key.is_some(), "is": now.is, "new": new, "notes": notes, "error": now.error, "have": now.have, "size": now.size})
    }

    fn tell(&self, change: impl FnOnce(&mut Now)) {
        change(&mut self.now.lock().unwrap());
        (self.emit)("update", self.state());
    }

    /// Whether there is a newer version. One that is here already is as good as found.
    pub async fn look(&self) -> Result<()> {
        if self.key.is_none() {
            return Err(Error::new("update", "This version of Fireshare can't update itself."));
        }
        let _one = self.one.lock().await;
        let before = self.now.lock().unwrap().is;
        self.tell(|n| (n.is, n.error) = (Is::Looking, None));
        let result = self.ask().await;
        let waiting = self.waiting().map(|w| w.version);
        self.tell(|n| match &result {
            Ok(found) => {
                n.is = match found { Some(f) if waiting.as_ref() == Some(&f.version) => Is::Ready, Some(_) => Is::Found, None if waiting.is_some() => Is::Ready, None => Is::Newest };
                n.found = found.clone();
            }
            Err(e) => (n.is, n.error) = (before, Some(e.clone())),
        });
        result.map(|_| ())
    }

    async fn ask(&self) -> Result<Option<Found>> {
        let odd = || Error::new("update", "What was found about newer versions makes no sense. Try again later.");
        let listed: Listed = serde_json::from_slice(&api::read(open(&self.list).await?, 256 * 1024).await?).map_err(|_| odd())?;
        number(&listed.version).ok_or_else(odd)?;
        if !self.is_newer(&listed.version) {
            return Ok(None);
        }
        let place = listed.platforms.get(PLATFORM).cloned().ok_or_else(odd)?;
        Ok(Some(Found { version: listed.version.trim_start_matches('v').into(), notes: listed.notes.chars().take(4000).collect(), place }))
    }

    /// Downloads what was found, and keeps it if it's signed.
    pub async fn fetch(&self) -> Result<()> {
        let _one = self.one.lock().await;
        let (Some(found), Some(key)) = (self.now.lock().unwrap().found.clone(), &self.key) else {
            return if self.waiting().is_some() { Ok(()) } else { Err(Error::new("update", "There's no newer version to download.")) };
        };
        if self.waiting().is_some_and(|w| w.version == found.version) {
            return Ok(());
        }
        self.tell(|n| (n.is, n.error, n.have, n.size) = (Is::Fetching, None, 0, 0));
        let result = self.get(&found, key).await;
        self.tell(|n| match &result {
            Ok(()) => n.is = Is::Ready,
            Err(e) => (n.is, n.error) = (Is::Found, Some(e.clone())),
        });
        result
    }

    async fn get(&self, found: &Found, key: &PublicKey) -> Result<()> {
        let cut = || Error::new("offline", "The download was cut off. Try again.");
        let response = open(&found.place.url).await?;
        let size = response.content_length().unwrap_or(0);
        if size > LARGEST as u64 {
            return Err(unsigned());
        }
        let (mut installer, mut parts, mut last) = (Vec::with_capacity(size as usize), response.bytes_stream(), Instant::now());
        while let Some(part) = parts.next().await {
            installer.extend_from_slice(&part.map_err(|_| cut())?);
            if installer.len() > LARGEST {
                return Err(unsigned());
            }
            if last.elapsed() >= Duration::from_millis(150) {
                last = Instant::now();
                self.tell(|n| (n.have, n.size) = (installer.len() as u64, size));
            }
        }
        if size > 0 && (installer.len() as u64) < size {
            return Err(cut());
        }
        check(key, &found.version, &found.place.signature, &installer)?;
        let _ = std::fs::remove_dir_all(&self.folder);
        std::fs::create_dir_all(&self.folder).map_err(disk)?;
        std::fs::write(self.folder.join(file_name(&found.version)), installer).map_err(disk)?;
        self.keep(&Waiting { version: found.version.clone(), signature: found.place.signature.clone(), notes: found.notes.clone(), tried: false })
    }

    /// Starts the installer that is here. It closes the app, or finds it closed, and opens the
    /// new one. `quiet` is for an app that was started with Windows, and stays beside the clock.
    pub fn install(&self, quiet: bool) -> Result<()> {
        let (Some(waiting), Some(key)) = (self.waiting(), &self.key) else { return Err(Error::new("update", "There's no newer version to install.")) };
        let file = self.folder.join(file_name(&waiting.version));
        // It has been on the disk since it was checked.
        if let Err(e) = std::fs::read(&file).map_err(disk).and_then(|installer| check(key, &waiting.version, &waiting.signature, &installer)) {
            let _ = std::fs::remove_dir_all(&self.folder);
            self.tell(|n| (n.is, n.error) = (if n.found.is_some() { Is::Found } else { Is::Unknown }, Some(e.clone())));
            return Err(e);
        }
        self.keep(&Waiting { tried: true, ..waiting })?;
        if !cfg!(windows) {
            return Err(Error::new("update", "Only Fireshare for Windows can do that."));
        }
        // Shows how far it is and asks nothing, opens the app after, and keeps its shortcuts as they are.
        let mut installer = std::process::Command::new(file);
        installer.args(["/P", "/R", "/UPDATE"]);
        if quiet {
            installer.args(["/ARGS", "--quiet"]);
        }
        installer.spawn().map(|_| ()).map_err(|_| Error::new("update", "Windows didn't let the update start. Try again, or download it from the website."))
    }

    /// As the app starts, with updates left to it. Only once for each: one that fails would
    /// otherwise keep the app from ever opening.
    pub fn install_waiting(&self, quiet: bool) -> bool {
        self.waiting().is_some_and(|w| !w.tried) && self.install(quiet).is_ok()
    }
}

fn disk(_: std::io::Error) -> Error {
    Error::new("disk", "The update could not be saved. Check that there is room on the disk.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    // Made with `tauri signer` for this test, and the private half thrown away.
    const PUBLIC: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDMyNEJGOUFFNzhERUFGRUUKUldUdXI5NTRydmxMTXRTTTIzUlRiNjVESTQ4cStNZGR1c0RtRGJERTJPdlhEMllweDQwM0FZME4K";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUdXI5NTRydmxMTXBxUzh1M3JNTldYL2VvVTEvUlpzSTZaZDRuSE0zT1B2ajVtaWdVK09NQ1ZIRTA3aWpQWmVNaWhjRUdvdUZjVWIyRlFNaEZ1Z0tDdTQ5V2hHMFNQUEE4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTY1Nzc4CWZpbGU6RmlyZXNoYXJlXzkuOS45X3g2NC1zZXR1cC5leGUKUEJ0SWF2Z1lSaXh6TDIxMmVCeHBkVHQzUHNPOERWQ1hDVnlHNllYNS9JQ2h3YmtvcXBJSXhCZE5SczRTVU9nc0tEUVJMWERJSkJLdlpVWUdaWmhmRFE9PQo=";
    const INSTALLER: &[u8] = b"not really an installer";

    /// A release over HTTP: the list, and an installer it leads to by way of a redirect.
    async fn release(version: &str, installer: &'static [u8]) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let list = json!({"version": version, "notes": "Better.", "platforms": {PLATFORM: {"url": format!("{at}/there"), "signature": SIGNATURE}}}).to_string();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let mut buf = vec![0; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let asked = String::from_utf8_lossy(&buf[..n]).to_string();
                let (head, body): (&str, &[u8]) = if asked.starts_with("GET /there") { ("302 Found\r\nlocation: /installer", b"") } else if asked.starts_with("GET /installer") { ("200 OK", installer) } else { ("200 OK", list.as_bytes()) };
                let _ = s.write_all(&[format!("HTTP/1.1 {head}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()).as_bytes(), body].concat()).await;
            }
        });
        format!("{at}/latest.json")
    }

    fn folder() -> PathBuf {
        std::env::temp_dir().join(format!("fireshare-update-{:x}", rand::random::<u64>()))
    }

    fn app(list: &str, version: &str, data: &Path) -> Updates {
        Updates::from(list, PUBLIC, version, data, Arc::new(|_: &str, _: Value| ()))
    }

    #[test]
    fn numbers() {
        assert_eq!(number("v1.2.3"), Some([1, 2, 3]));
        assert!(number("0.10.0") > number("0.9.12"));
        for bad in ["", "1.2", "1.2.3.4", "1.2.3-beta", "1.2.x", "../1.2.3"] {
            assert_eq!(number(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_key_is_empty_or_good() {
        assert!(KEY.trim().is_empty() || key(KEY).is_some());
    }

    #[tokio::test]
    async fn a_newer_version_is_found_and_kept_until_it_is_installed() {
        let (data, list) = (folder(), release("9.9.9", INSTALLER).await);
        let one = app(&list, "0.1.0", &data);
        one.look().await.unwrap();
        assert_eq!((one.state()["is"].as_str(), one.state()["new"].as_str()), (Some("found"), Some("9.9.9")));
        assert!(one.waiting().is_none());
        one.fetch().await.unwrap();
        assert_eq!(one.state()["is"], "ready");
        // Also after the app was closed, and it isn't fetched twice.
        let one = app("http://127.0.0.1:1/", "0.1.0", &data);
        assert_eq!((one.state()["is"].as_str(), one.state()["new"].as_str()), (Some("ready"), Some("9.9.9")));
        // Gone once this is that version.
        assert_eq!(app(&list, "9.9.9", &data).state()["new"], Value::Null);
        assert!(!data.join("update").exists());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[tokio::test]
    async fn nothing_else_is_taken_for_one() {
        let data = folder();
        // Not newer.
        let one = app(&release("9.9.9", INSTALLER).await, "10.0.0", &data);
        one.look().await.unwrap();
        assert_eq!(one.state()["is"], "newest");
        assert!(one.fetch().await.is_err());
        // Not what was signed, and signed as another version than the list says.
        for (version, installer) in [("9.9.9", b"something else entirely".as_slice()), ("9.9.10", INSTALLER)] {
            let one = app(&release(version, installer).await, "0.1.0", &data);
            one.look().await.unwrap();
            assert_eq!(one.fetch().await.unwrap_err().code, "update");
            assert_eq!(one.state()["is"], "found");
            assert!(!data.join("update").exists());
        }
        // Without the owner's key.
        let none = Updates::from(&release("9.9.9", INSTALLER).await, "", "0.1.0", &data, Arc::new(|_: &str, _: Value| ()));
        assert_eq!(none.state()["able"], false);
        assert!(none.look().await.is_err());
    }

    #[tokio::test]
    async fn one_changed_on_the_disk_is_not_started() {
        let data = folder();
        let one = app(&release("9.9.9", INSTALLER).await, "0.1.0", &data);
        one.look().await.unwrap();
        one.fetch().await.unwrap();
        std::fs::write(data.join("update").join(file_name("9.9.9")), "bad").unwrap();
        assert!(!one.install_waiting(false));
        assert!(!data.join("update").exists());
        assert_eq!(one.state()["is"], "found");
        // One that was tried before isn't tried by itself again.
        one.fetch().await.unwrap();
        one.keep(&Waiting { tried: true, ..one.waiting().unwrap() }).unwrap();
        assert!(!one.install_waiting(false));
        assert!(one.waiting().is_some());
        let _ = std::fs::remove_dir_all(&data);
    }
}
