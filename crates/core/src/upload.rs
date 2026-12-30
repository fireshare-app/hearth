//! Sending files. A video goes in parts, which a dropped connection or a restart of the app
//! doesn't lose: the server says which it has. Pictures go whole.
use crate::api::{self, Api};
use crate::net;
use crate::{Error, Result};
use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::multipart::{Form, Part};
use reqwest::{Body, Method};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

/// Below what the proxies people put in front of a server take (Cloudflare: 100 MB).
const PART: u64 = 32 * 1024 * 1024;
const MOST_PARTS: u64 = 20_000;
const AT_ONCE: usize = 3;
const TRIES: u32 = 6;

pub const VIDEOS: [&str; 4] = ["mp4", "m4v", "mov", "webm"];
pub const IMAGES: [&str; 6] = ["jpg", "jpeg", "png", "webp", "gif", "avif"];

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Video,
    Image,
}

pub fn kind_of(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if VIDEOS.contains(&ext.as_str()) { Some(Kind::Video) } else if IMAGES.contains(&ext.as_str()) { Some(Kind::Image) } else { None }
}

/// What goes along with a file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Details {
    pub title: Option<String>,
    pub folder: Option<String>,
    pub game_id: Option<u64>,
    pub tag_ids: Vec<u64>,
    /// Only for those with its link, or for everyone. Unsaid, it's as the server has it.
    pub private: Option<bool>,
    /// Seen in the room it is posted to and in the app, and not in the website's lists.
    pub chat_only: bool,
}

impl Details {
    fn put(&self, mut form: Form) -> Form {
        for (key, value) in [("title", self.title.clone()), ("folder", self.folder.clone()), ("game_id", self.game_id.map(|n| n.to_string())),
                             ("tag_ids", (!self.tag_ids.is_empty()).then(|| self.tag_ids.iter().map(u64::to_string).collect::<Vec<_>>().join(","))),
                             ("private", self.private.map(|p| p.to_string())),
                             ("chat_only", self.chat_only.then(|| "1".to_string()))] {
            if let Some(value) = value {
                form = form.text(key, value);
            }
        }
        form
    }
}

/// Called with how many bytes of the file the server has or is being sent.
pub type Progress = Arc<dyn Fn(u64) + Send + Sync>;

struct File {
    path: PathBuf,
    name: String,
    size: u64,
    modified: u64,
    changed: std::time::SystemTime,
    /// While it's on, parts are sent slowly, for what else uses the connection.
    slow: Option<Arc<AtomicBool>>,
}

/// How long to wait after each piece of 256 KB, of which `AT_ONCE` go at a time: about 1 MB a second.
const BREATHER: Duration = Duration::from_millis(750);

fn gone(_: std::io::Error) -> Error {
    Error::new("file", "That file can't be read. It may have been moved, or another program has it open.")
}

impl File {
    async fn open(path: &Path) -> Result<File> {
        let about = tokio::fs::metadata(path).await.map_err(gone)?;
        let name = path.file_name().and_then(|n| n.to_str()).map(str::to_string);
        let (true, Some(name)) = (about.is_file(), name) else { return Err(Error::new("file", "That isn't a file.")) };
        if about.len() == 0 {
            return Err(Error::new("file", "That file is empty."));
        }
        let changed = about.modified().map_err(gone)?;
        let modified = changed.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        Ok(File { path: path.into(), name, size: about.len(), modified, changed, slow: None })
    }

    /// A stretch of the file, counted as it is read. A recording still being written, or one
    /// saved over, would come out as a mix of two files.
    async fn stretch(&self, from: u64, len: u64, sent: Arc<AtomicU64>, tell: Arc<dyn Fn() + Send + Sync>) -> Result<Part> {
        let mut file = tokio::fs::File::open(&self.path).await.map_err(gone)?;
        let about = file.metadata().await.map_err(gone)?;
        if about.len() != self.size || about.modified().ok() != Some(self.changed) {
            return Err(Error::new("changed", "The file changed while it was uploading. If it's still being recorded, wait until it's done."));
        }
        file.seek(std::io::SeekFrom::Start(from)).await.map_err(gone)?;
        let slow = self.slow.clone();
        let body = ReaderStream::with_capacity(file.take(len), 256 * 1024).inspect_ok(move |bytes| {
            sent.fetch_add(bytes.len() as u64, Ordering::Relaxed);
            tell();
        }).then(move |bytes| {
            let wait = slow.as_ref().is_some_and(|s| s.load(Ordering::Relaxed));
            async move {
                if wait {
                    tokio::time::sleep(BREATHER).await;
                }
                bytes
            }
        });
        Ok(Part::stream_with_length(Body::wrap_stream(body), len))
    }
}

/// This upload's name on the server. The same file has the same one next time, so it carries
/// on after a restart, and only this device could know it: it is made with its token.
fn upload_id(token: &str, file: &File, folder: &str) -> String {
    let mut hash = Sha256::new();
    for part in [token, &file.path.to_string_lossy(), folder, &format!("{}/{}/{PART}", file.size, file.modified)] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    hash.finalize().iter().take(20).map(|b| format!("{b:02x}")).collect()
}

/// Whether trying again could help. An error of the server's own isn't sent the file again:
/// it may well have failed after taking all of it.
fn passing(e: &Error) -> bool {
    matches!(e.code, "offline" | "wait")
}

/// How much of a file the server knows it by.
const KNOWN_BY: u64 = 16 * 1024 * 1024;

/// What the server has this file as, if it does. Only the file's hash is sent.
pub async fn known(api: &Api, token: &str, path: &Path, chat_only: bool) -> Result<Option<String>> {
    let Some(kind) = kind_of(path) else { return Ok(None) };
    let mut start = Vec::new();
    tokio::fs::File::open(path).await.map_err(gone)?.take(KNOWN_BY).read_to_end(&mut start).await.map_err(gone)?;
    let body = json!({"kind": kind, "hash": hash(&start), "chat_only": chat_only});
    let found = api.ask(token, "POST", "/api/app/known-file", &[], Some(&body)).await?;
    Ok(found["id"].as_str().map(str::to_string))
}

/// As the server writes it.
fn hash(bytes: &[u8]) -> String {
    format!("{:032x}", xxhash_rust::xxh3::xxh3_128(bytes))
}

pub async fn send(api: &Api, token: &str, path: &Path, details: &Details, progress: Progress) -> Result<()> {
    send_gently(api, token, path, details, progress, None).await
}

/// A video that can be slowed down on its way.
pub async fn send_gently(api: &Api, token: &str, path: &Path, details: &Details, progress: Progress, slow: Option<Arc<AtomicBool>>) -> Result<()> {
    match kind_of(path) {
        Some(Kind::Video) => video(api, token, path, details, progress, slow).await,
        Some(Kind::Image) => image(api, token, path, details, progress).await,
        None => Err(Error::new("type", "Hearth takes MP4, MOV, WebM, JPG, PNG, WebP, GIF and AVIF files.")),
    }
}

async fn image(api: &Api, token: &str, path: &Path, details: &Details, progress: Progress) -> Result<()> {
    let file = File::open(path).await?;
    let sent = Arc::new(AtomicU64::new(0));
    let tell = { let sent = sent.clone(); Arc::new(move || progress(sent.load(Ordering::Relaxed))) };
    let part = file.stretch(0, file.size, sent, tell).await?.file_name(file.name.clone());
    let form = details.put(Form::new().part("file", part));
    let request = api.request(Method::POST, "/api/upload/image", Some(token))?.multipart(form).timeout(Duration::from_secs(1800));
    api::answer(request.send().await.map_err(net::failed)?).await.map(|_| ())
}

async fn video(api: &Api, token: &str, path: &Path, details: &Details, progress: Progress, slow: Option<Arc<AtomicBool>>) -> Result<()> {
    let file = File { slow, ..File::open(path).await? };
    let total = file.size.div_ceil(PART);
    if total > MOST_PARTS {
        return Err(Error::new("file", "That file is too large to upload."));
    }
    let folder = details.folder.clone().unwrap_or_default();
    let id = upload_id(token, &file, &folder);
    let mut query = vec![("id".to_string(), id.clone())];
    if !folder.is_empty() {
        query.push(("folder".into(), folder));
    }
    let length = |n: u64| if n == total { file.size - (total - 1) * PART } else { PART };

    let mut tries = 0;
    let mut left_before = u64::MAX;
    loop {
        let here = match api.ask(token, "GET", "/api/app/upload-parts", &query, None).await {
            Ok(v) => v["parts"].as_array().map(|p| p.iter().filter_map(|n| n.as_u64()).filter(|n| (1..=total).contains(n)).collect::<Vec<_>>()).unwrap_or_default(),
            Err(e) if passing(&e) && tries < TRIES => {
                tries += 1;
                wait(tries).await;
                continue;
            }
            Err(e) => return Err(e),
        };
        let mut missing: Vec<u64> = (1..=total).filter(|n| !here.contains(n)).collect();
        // Getting somewhere starts the count again: a poor connection may take many goes.
        if (missing.len() as u64) < left_before {
            left_before = missing.len() as u64;
            tries = 0;
        }
        if missing.is_empty() {
            // All there and never joined: the last part again has the server do it.
            missing.push(total);
        }
        let sent = Arc::new(AtomicU64::new(file.size - missing.iter().map(|n| length(*n)).sum::<u64>()));
        let tell: Arc<dyn Fn() + Send + Sync> = {
            let (sent, progress) = (sent.clone(), progress.clone());
            Arc::new(move || progress(sent.load(Ordering::Relaxed)))
        };
        tell();
        let one = |n: u64| {
            let (file, id, sent, tell) = (&file, &id, sent.clone(), tell.clone());
            async move {
                let part = file.stretch((n - 1) * PART, length(n), sent, tell).await?.file_name("blob");
                let form = Form::new().text("chunkPart", n.to_string()).text("totalChunks", total.to_string())
                    .text("checkSum", id.clone()).text("fileSize", file.size.to_string()).text("fileName", file.name.clone())
                    .text("lastModified", file.modified.to_string());
                let form = details.put(form).part("blob", part);
                let request = api.request(Method::POST, "/api/uploadChunked", Some(token))?.multipart(form)
                    // The part that completes a large file waits while the server joins it.
                    .timeout(Duration::from_secs(3600));
                let response = request.send().await.map_err(net::failed)?;
                let done = response.status().as_u16() == 201;
                api::answer(response).await.map(|_| done)
            }
        };
        // The first alone: one that is refused (type, size, room) is refused before the rest go.
        let result: Result<bool> = async {
            let first = one(missing[0]).await?;
            let rest: Vec<bool> = stream::iter(missing[1..].iter().copied().map(&one)).buffer_unordered(AT_ONCE).try_collect().await?;
            Ok(first || rest.into_iter().any(|d| d))
        }.await;
        match result {
            Ok(true) => return Ok(()),
            // Every part taken and none said it was the last: they are being joined, or a
            // part went missing. Asking again tells which.
            Ok(false) => {
                let left = api.ask(token, "GET", "/api/app/upload-parts", &query, None).await?;
                if left["parts"].as_array().is_some_and(|p| p.is_empty()) {
                    return Ok(());
                }
                tries += 1;
            }
            Err(e) if passing(&e) && tries < TRIES => tries += 1,
            Err(e) => return Err(e),
        }
        if tries > TRIES {
            return Err(Error::new("server", "The server could not put the file together. Try again."));
        }
        wait(tries).await;
    }
}

async fn wait(tries: u32) {
    tokio::time::sleep(Duration::from_secs(2u64.pow(tries.min(5)))).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_the_one_the_server_makes() {
        assert_eq!(hash(b""), "99aa06d3014798d86001c324468d497f");
    }
}
