//! Pictures from servers, kept on this PC: a page of clips is there at once when it is opened
//! again. A kept one is shown first, and whether it changed is asked afterwards.
use crate::media::{self, Media};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long one is good without asking, when the server would have it asked about every time.
const REST: Duration = Duration::from_secs(5 * 60);
/// A thumbnail takes some 30 KB. A picture larger than this is fetched each time.
const MOST_EACH: usize = 4 * 1024 * 1024;
const MOST_ALL: u64 = 300 * 1024 * 1024;

pub struct Pictures {
    folder: PathBuf,
    /// Those being asked about now, so that one shown twenty times is asked about once.
    asking: Mutex<HashSet<PathBuf>>,
    count: AtomicU64,
}

pub struct Kept {
    pub media: Media,
    pub etag: Option<String>,
    /// Whether to ask if it is still the same.
    pub old: bool,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Pictures {
    pub fn open(folder: PathBuf) -> Pictures {
        Pictures { folder, asking: Default::default(), count: AtomicU64::new(1) }
    }

    /// `server` is the app's own name for it, from its list. A path is only ever hashed.
    fn file(&self, server: &str, path: &str) -> PathBuf {
        let name: String = Sha256::digest(path.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        self.folder.join(server).join(name)
    }

    pub fn get(&self, server: &str, path: &str) -> Option<Kept> {
        let all = std::fs::read(self.file(server, path)).ok()?;
        let end = all.iter().position(|b| *b == b'\n')?;
        let about: Value = serde_json::from_slice(&all[..end]).ok()?;
        let kind = about["kind"].as_str().and_then(media::allowed)?;
        Some(Kept {
            media: Media::picture(kind, all[end + 1..].to_vec()),
            etag: about["etag"].as_str().map(str::to_string),
            old: about["until"].as_u64().is_none_or(|until| until <= now()),
        })
    }

    /// Keeps it if the server lets it be kept, and else sees to it that no older one is.
    pub fn keep(&self, server: &str, path: &str, m: &Media) {
        match (m.keep, m.kind()) {
            (Some(rest), Some(kind)) if m.status == 200 && kind.starts_with("image/") && m.body.len() <= MOST_EACH => {
                self.write(server, path, kind, m.etag(), now() + rest.max(REST).as_secs(), &m.body);
            }
            _ => self.drop_one(server, path),
        }
    }

    /// It hasn't changed. Whether it may be kept can have.
    pub fn still(&self, server: &str, path: &str, kept: Kept, keep: Option<Duration>) {
        match (keep, kept.media.kind()) {
            (Some(rest), Some(kind)) => self.write(server, path, kind, kept.etag.as_deref(), now() + rest.max(REST).as_secs(), &kept.media.body),
            _ => self.drop_one(server, path),
        }
    }

    /// Not being able to is no trouble: the picture is fetched again the next time.
    fn write(&self, server: &str, path: &str, kind: &str, etag: Option<&str>, until: u64, body: &[u8]) {
        let file = self.file(server, path);
        let new = file.with_extension(format!("{}.new", self.count.fetch_add(1, Ordering::Relaxed)));
        let mut all = json!({"kind": kind, "etag": etag, "until": until}).to_string().into_bytes();
        all.push(b'\n');
        all.extend_from_slice(body);
        let _ = std::fs::create_dir_all(self.folder.join(server));
        if std::fs::write(&new, all).is_err() || std::fs::rename(&new, &file).is_err() {
            let _ = std::fs::remove_file(&new);
        }
    }

    pub fn drop_one(&self, server: &str, path: &str) {
        let _ = std::fs::remove_file(self.file(server, path));
    }

    /// All of a server's, when it is signed out of.
    pub fn forget(&self, server: &str) {
        let _ = std::fs::remove_dir_all(self.folder.join(server));
    }

    /// True for the first to ask about a picture, until `asked`.
    pub fn ask(&self, server: &str, path: &str) -> bool {
        self.asking.lock().unwrap().insert(self.file(server, path))
    }

    pub fn asked(&self, server: &str, path: &str) {
        self.asking.lock().unwrap().remove(&self.file(server, path));
    }

    /// Takes away what is of no server in the app, and the oldest of what is too much.
    pub fn tidy(folder: &Path, servers: &[String]) {
        tidy(folder, servers, MOST_ALL);
    }
}

fn tidy(folder: &Path, servers: &[String], most: u64) {
    let mut files = Vec::new();
    for of in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if !servers.iter().any(|s| of.file_name() == s.as_str()) {
            let _ = std::fs::remove_dir_all(of.path());
            continue;
        }
        for file in std::fs::read_dir(of.path()).into_iter().flatten().flatten() {
            if let Ok(about) = file.metadata() {
                files.push((about.modified().unwrap_or(UNIX_EPOCH), about.len(), file.path()));
            }
        }
    }
    files.sort();
    let mut all: u64 = files.iter().map(|f| f.1).sum();
    for (_, size, path) in files {
        if all <= most {
            break;
        }
        let _ = std::fs::remove_file(path);
        all -= size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        std::env::temp_dir().join(format!("fireshare-pictures-{:x}", rand::random::<u64>()))
    }

    #[test]
    fn what_is_kept() {
        let folder = folder();
        let p = Pictures::open(folder.clone());
        let mut m = Media::picture("image/webp", b"one\ntwo".to_vec());
        p.keep("a", "/x", &m);
        assert!(p.get("a", "/x").is_none(), "the server didn't say it may be");
        m.keep = Some(Duration::ZERO);
        p.keep("a", "/x", &m);
        let kept = p.get("a", "/x").unwrap();
        assert_eq!((kept.media.body.as_slice(), kept.media.kind(), kept.old), (b"one\ntwo".as_slice(), Some("image/webp"), false));
        assert!(p.get("b", "/x").is_none() && p.get("a", "/y").is_none());
        p.write("a", "/old", "image/webp", Some("\"1\""), 1, b"old");
        let old = p.get("a", "/old").unwrap();
        assert_eq!((old.old, old.etag.as_deref()), (true, Some("\"1\"")));
        // One changed on the disk is still only ever a picture.
        p.write("a", "/page", "text/html", None, u64::MAX, b"<script>");
        assert!(p.get("a", "/page").is_none());
        m.keep = None;
        p.keep("a", "/x", &m);
        assert!(p.get("a", "/x").is_none());
        assert!(p.ask("a", "/x") && !p.ask("a", "/x"));
        p.asked("a", "/x");
        assert!(p.ask("a", "/x"));
        p.forget("a");
        assert!(p.get("a", "/old").is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn it_stays_small() {
        let folder = folder();
        let p = Pictures::open(folder.clone());
        for (server, path) in [("a", "/1"), ("a", "/2"), ("gone", "/3")] {
            p.write(server, path, "image/webp", None, u64::MAX, &[0; 1000]);
        }
        tidy(&folder, &["a".to_string()], 1500);
        assert!(!folder.join("gone").exists());
        assert_eq!(std::fs::read_dir(folder.join("a")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
