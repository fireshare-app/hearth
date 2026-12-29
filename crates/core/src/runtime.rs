//! OBS, which sends a shared screen and records games. It isn't part of the installer: the
//! first time someone does either, the files that takes come out of OBS's own release on
//! GitHub, some 22 MB of its 236. Every file is checked against the list built into the app (tools/obs_manifest.py),
//! so it doesn't matter who answers for that address: other files are never kept, let alone
//! run.
use crate::{Error, Result, api, net};
use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const LIST: &str = include_str!("obs-33.0.3.json");
/// Files this near each other in the archive are fetched together.
const GAP: u64 = 128 * 1024;
/// Holds which list the files were on: an update of the app can need more of the same OBS.
const DONE: &str = "complete";

#[derive(Deserialize)]
struct Manifest {
    version: String,
    url: String,
    files: Vec<File>,
}

#[derive(Deserialize, Clone)]
struct File {
    path: String,
    offset: u64,
    packed: u64,
    size: u64,
    method: String,
    sha256: String,
}

fn manifest() -> Manifest {
    serde_json::from_str(LIST).expect("the list is part of the app")
}

/// FFmpeg, which cuts clips. It comes the same way, from the builds FFmpeg's own site links to.
const CUTTER: &str = include_str!("ffmpeg-9.1.json");

fn cutter() -> Manifest {
    serde_json::from_str(CUTTER).expect("the list is part of the app")
}

pub fn ffmpeg(data: &Path) -> PathBuf {
    data.join(format!("ffmpeg-{}", cutter().version)).join("ffmpeg.exe")
}

pub fn ffmpeg_size() -> u64 {
    cutter().files.iter().map(|f| f.packed).sum()
}

pub async fn download_ffmpeg(data: &Path, progress: impl Fn(u64) + Send + Sync) -> Result<()> {
    let (list, place) = (cutter(), ffmpeg(data));
    match place.parent() {
        Some(folder) if !place.is_file() => get(&list.url, &list.files, folder, &progress).await,
        _ => Ok(()),
    }
}

pub fn folder(data: &Path) -> PathBuf {
    data.join(format!("obs-{}", manifest().version))
}

/// OBS is made with Microsoft's C++ compiler, and needs its runtime. Most PCs that play games
/// have it, but it isn't a part of Windows, and OBS's own installer is what usually adds it.
pub fn needs_microsoft_runtime() -> bool {
    cfg!(windows) && {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32");
        ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"].iter().any(|f| !system.join(f).is_file())
    }
}

/// Whether sharing works. It has needed the same files since the app's first list.
pub fn ready(data: &Path) -> bool {
    folder(data).join(DONE).is_file()
}

/// Whether everything on the list is here, which recording needs.
pub fn complete(data: &Path) -> bool {
    std::fs::read_to_string(folder(data).join(DONE)).is_ok_and(|mark| mark == list_mark(&manifest().files))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn list_mark(files: &[File]) -> String {
    let mut hash = Sha256::new();
    for f in files {
        hash.update(format!("{} {}\n", f.path, f.sha256));
    }
    hex(&hash.finalize())
}

/// What an earlier list didn't have, and anything that isn't its right size.
fn missing(data: &Path) -> Vec<File> {
    let (folder, have) = (folder(data), ready(data));
    manifest().files.into_iter().filter(|f| !have || !std::fs::metadata(folder.join(&f.path)).is_ok_and(|m| m.len() == f.size)).collect()
}

pub fn version() -> String {
    manifest().version
}

/// The folders of other versions, and what a download that was cut off left.
fn others(data: &Path) -> Vec<PathBuf> {
    let ours = folder(data);
    std::fs::read_dir(data).into_iter().flatten().flatten().map(|f| f.path())
        .filter(|p| *p != ours && p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("obs-"))).collect()
}

/// Whether the one here is from an app before this one, which came with another OBS.
pub fn outdated(data: &Path) -> bool {
    !ready(data) && others(data).iter().any(|p| p.join(DONE).is_file())
}

/// How much there is to fetch. `again` is for all of it, whatever is here.
pub fn download_size(data: &Path, again: bool) -> u64 {
    if again { manifest().files } else { missing(data) }.iter().map(|f| f.packed).sum()
}

fn broken() -> Error {
    Error::new("obs", "What was downloaded isn't what OBS released, so it wasn't kept. Try again on another network.")
}

/// The files in stretches of the archive, each fetched in one go.
fn stretches(files: &[File]) -> Vec<Vec<File>> {
    let mut sorted = files.to_vec();
    sorted.sort_by_key(|f| f.offset);
    let mut out: Vec<Vec<File>> = Vec::new();
    for f in sorted {
        match out.last_mut() {
            Some(s) if s.last().is_some_and(|l| f.offset - (l.offset + l.packed) <= GAP) => s.push(f),
            _ => out.push(vec![f]),
        }
    }
    out
}

fn unpack(f: &File, packed: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    match f.method.as_str() {
        "stored" => out.extend_from_slice(packed),
        // No further than it should be, whatever was sent.
        "deflate" => { flate2::read::DeflateDecoder::new(packed).take(f.size + 1).read_to_end(&mut out).map_err(|_| broken())?; }
        _ => return Err(broken()),
    }
    let found = hex(&Sha256::digest(&out));
    if out.len() as u64 != f.size || found != f.sha256 { Err(broken()) } else { Ok(out) }
}

pub async fn download(data: &Path, again: bool, progress: impl Fn(u64) + Send + Sync) -> Result<()> {
    let list = manifest();
    if !again && ready(data) {
        return add(&list, &missing(data), &folder(data), &progress).await;
    }
    get(&list.url, &list.files, &folder(data), &progress).await?;
    for old in others(data) {
        let _ = tokio::fs::remove_dir_all(old).await;
    }
    Ok(())
}

fn disk(_: std::io::Error) -> Error {
    Error::new("disk", "OBS could not be saved. Check that there is room on the disk.")
}

/// Puts the files that are missing beside the ones here, which may be in use by a share.
async fn add(list: &Manifest, files: &[File], to: &Path, progress: &(impl Fn(u64) + Send + Sync)) -> Result<()> {
    let new = to.with_extension("new");
    let _ = tokio::fs::remove_dir_all(&new).await;
    let result = async {
        if !files.is_empty() {
            fetch(&list.url, files, &new, progress).await?;
        }
        for f in files {
            let place = to.join(&f.path);
            if let Some(folder) = place.parent() {
                tokio::fs::create_dir_all(folder).await.map_err(disk)?;
            }
            tokio::fs::rename(new.join(&f.path), place).await.map_err(|_| Error::new("obs", "OBS is being used, so nothing was added to it. Stop sharing and try again."))?;
        }
        tokio::fs::write(to.join(DONE), list_mark(&list.files)).await.map_err(disk)
    }.await;
    let _ = tokio::fs::remove_dir_all(&new).await;
    result
}

async fn get(url: &str, files: &[File], to: &Path, progress: &(impl Fn(u64) + Send + Sync)) -> Result<()> {
    let new = to.with_extension("new");
    let _ = tokio::fs::remove_dir_all(&new).await;
    let result = async {
        fetch(url, files, &new, progress).await?;
        tokio::fs::write(new.join(DONE), list_mark(files)).await.map_err(disk)?;
        replace(&new, to).await
    }.await;
    if result.is_err() {
        let _ = tokio::fs::remove_dir_all(&new).await;
    }
    result
}

/// The files, each checked, in a folder of their own.
async fn fetch(url: &str, files: &[File], new: &Path, progress: &(impl Fn(u64) + Send + Sync)) -> Result<()> {
    tokio::fs::create_dir_all(new).await.map_err(disk)?;
    let got = Arc::new(AtomicU64::new(0));
    // GitHub hands the download over to its file store.
    let place = follow(url).await?;
    let one = |files: Vec<File>| {
        let (new, place) = (new.to_path_buf(), place.clone());
        let got = &got;
        async move {
            let first = files[0].offset;
            let last = files.last().map_or(0, |f| f.offset + f.packed);
            let mut tries = 0;
            // A large one in pieces, so that there is something to see of it.
            let body = loop {
                match pieces(&place, first, last, &|n| progress(got.fetch_add(n, Ordering::Relaxed) + n)).await {
                    Ok(body) => break body,
                    Err(e) if tries == 2 => return Err(e),
                    Err(_) => tries += 1,
                }
                tokio::time::sleep(Duration::from_secs(1 << tries)).await;
            };
            for f in files {
                let from = (f.offset - first) as usize;
                let packed = body.get(from..from + f.packed as usize).ok_or_else(broken)?;
                let out = unpack(&f, packed)?;
                // The paths are the app's own, from its list.
                let path = new.join(&f.path);
                if let Some(folder) = path.parent() {
                    tokio::fs::create_dir_all(folder).await.map_err(disk)?;
                }
                tokio::fs::write(path, out).await.map_err(disk)?;
            }
            Ok(())
        }
    };
    stream::iter(stretches(files).into_iter().map(&one)).buffer_unordered(4).try_collect::<Vec<()>>().await.map(|_| ())
}

/// Puts the new one where the old one is. The old one is moved away whole or not at all, so
/// there is one that works also when Windows won't let go of it.
async fn replace(new: &Path, to: &Path) -> Result<()> {
    let old = to.with_extension("old");
    let _ = tokio::fs::remove_dir_all(&old).await;
    let mut tries = 0;
    while to.exists() && tokio::fs::rename(to, &old).await.is_err() {
        // The program that was just ended holds on to its files for a moment.
        tries += 1;
        if tries == 10 {
            return Err(Error::new("obs", "OBS is being used, so it wasn't replaced. Stop sharing and try again."));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    if tokio::fs::rename(new, to).await.is_err() {
        let _ = tokio::fs::rename(&old, to).await;
        return Err(Error::new("disk", "OBS could not be saved. Try again."));
    }
    let _ = tokio::fs::remove_dir_all(&old).await;
    Ok(())
}

fn client() -> Result<reqwest::Client> {
    net::client(net::Leads::Anywhere, false)
}

/// Where the archive is after the redirects, each of which has to be to HTTPS.
async fn follow(url: &str) -> Result<url::Url> {
    let lost = || Error::new("obs", "OBS's download isn't where it was. Update the app, or try later.");
    let mut at: url::Url = url.parse().map_err(|_| lost())?;
    for _ in 0..5 {
        let r = client()?.get(at.clone()).header(http::header::RANGE, "bytes=0-0").send().await.map_err(net::failed)?;
        if r.status().as_u16() == 206 {
            return Ok(at);
        }
        let to = r.headers().get(http::header::LOCATION).and_then(|v| v.to_str().ok()).and_then(|l| at.join(l).ok());
        at = to.filter(|t| r.status().is_redirection() && (t.scheme() == "https" || cfg!(test))).ok_or_else(lost)?;
    }
    Err(lost())
}

async fn pieces(at: &url::Url, from: u64, to: u64, got: &(impl Fn(u64) + Send + Sync)) -> Result<Vec<u8>> {
    const PIECE: u64 = 4 * 1024 * 1024;
    let mut all = stream::iter((from..to).step_by(PIECE as usize)).map(|a| range(at, a, (a + PIECE).min(to))).buffered(4);
    let mut out = Vec::with_capacity((to - from) as usize);
    while let Some(piece) = all.next().await {
        let piece = piece?;
        got(piece.len() as u64);
        out.extend_from_slice(&piece);
    }
    Ok(out)
}

async fn range(at: &url::Url, from: u64, to: u64) -> Result<Vec<u8>> {
    let r = client()?.get(at.clone()).header(http::header::RANGE, format!("bytes={from}-{}", to - 1)).send().await.map_err(net::failed)?;
    if r.status().as_u16() != 206 {
        return Err(Error::new("obs", "OBS could not be downloaded. Try again later."));
    }
    let body = api::read(r, (to - from) as usize).await?;
    if body.len() as u64 == to - from { Ok(body) } else { Err(Error::new("offline", "The download was cut off.")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn the_list() {
        let m = manifest();
        assert!(m.url.starts_with("https://github.com/obsproject/obs-studio/releases/download/"));
        assert_eq!(m.version, "33.0.3");
        for f in &m.files {
            assert!(!f.path.contains("..") && !f.path.starts_with('/') && !f.path.contains('\\') && !f.path.contains(':'), "{}", f.path);
            assert!(!f.path.contains("hook") && !f.path.contains("inject"), "{}", f.path);
            assert_eq!(f.sha256.len(), 64);
        }
        for need in ["bin/64bit/obs.dll", "core/obs-webrtc/obs-webrtc.dll", "core/win-capture/win-capture.dll", "data/libobs/default.effect",
                     "core/obs-outputs/obs-outputs.dll", "core/obs-filters/obs-filters.dll", "bin/64bit/obs-ffmpeg-mux.exe"] {
            assert!(m.files.iter().any(|f| f.path == need), "{need}");
        }
        let parts = stretches(&m.files);
        assert_eq!(parts.iter().map(Vec::len).sum::<usize>(), m.files.len());
        assert!(parts.len() < 30, "{}", parts.len());
    }

    #[test]
    fn the_cutter() {
        let m = cutter();
        assert!(m.url.starts_with("https://github.com/GyanD/codexffmpeg/releases/download/9.1/"));
        assert!(m.files.iter().any(|f| f.path == "ffmpeg.exe" && f.sha256 == "ed8f66cb877087a96f5bbb40a2944f0e764f2ad8870d5cb647360d912e62bc07"));
        assert!(m.files.iter().all(|f| !f.path.contains(['/', '\\', ':'])));
    }

    /// A made-up archive over HTTP: "one" and "two", with room between.
    async fn archive(contents: &'static [u8]) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}/a.zip", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let mut buf = vec![0; 4096];
                let n = s.read(&mut buf).await.unwrap();
                let asked = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let (a, b) = asked.split("range: bytes=").nth(1).unwrap().lines().next().unwrap().split_once('-').unwrap();
                let part = &contents[a.parse::<usize>().unwrap()..=b.parse::<usize>().unwrap()];
                let head = format!("HTTP/1.1 206 Partial Content\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", part.len());
                s.write_all(&[head.as_bytes(), part].concat()).await.unwrap();
            }
        });
        at
    }

    #[tokio::test]
    async fn only_the_right_files_are_kept() {
        let hash = |b: &[u8]| hex(&Sha256::digest(b));
        let file = |path: &str, offset, text: &[u8]| File { path: path.into(), offset, packed: text.len() as u64, size: text.len() as u64, method: "stored".into(), sha256: hash(text) };
        let files = [file("bin/one.dll", 4, b"one"), file("data/two.txt", 10, b"two")];
        let to = std::env::temp_dir().join(format!("fireshare-obs-{:x}", rand::random::<u64>()));
        get(&archive(b"....one...two..").await, &files, &to, &|_| ()).await.unwrap();
        assert_eq!((std::fs::read(to.join("bin/one.dll")).unwrap(), std::fs::read(to.join("data/two.txt")).unwrap()), (b"one".to_vec(), b"two".to_vec()));
        // Again, over one that something was wrong with.
        std::fs::write(to.join("bin/one.dll"), "bad").unwrap();
        std::fs::write(to.join("stray"), "").unwrap();
        get(&archive(b"....one...two..").await, &files, &to, &|_| ()).await.unwrap();
        assert_eq!(std::fs::read(to.join("bin/one.dll")).unwrap(), b"one");
        assert!(!to.join("stray").exists() && !to.with_extension("old").exists());
        // One byte off, and nothing of it is left. What was there stays.
        let e = get(&archive(b"....one...twO..").await, &files, &to, &|_| ()).await.unwrap_err();
        assert_eq!(e.code, "obs");
        assert!(to.join(DONE).is_file() && !to.with_extension("new").exists());
        // A longer list, from an update: what is here stays as it is, and only the rest comes.
        std::fs::remove_file(to.join("data/two.txt")).unwrap();
        std::fs::write(to.join("bin/one.dll"), "mine").unwrap();
        let list = Manifest { version: "1".into(), url: archive(b"....one...two..").await, files: files.to_vec() };
        add(&list, &files[1..], &to, &|_| ()).await.unwrap();
        assert_eq!((std::fs::read(to.join("bin/one.dll")).unwrap(), std::fs::read(to.join("data/two.txt")).unwrap()), (b"mine".to_vec(), b"two".to_vec()));
        assert_eq!(std::fs::read_to_string(to.join(DONE)).unwrap(), list_mark(&files));
        assert_ne!(list_mark(&files), list_mark(&files[..1]));
        assert!(!to.with_extension("new").exists());
        std::fs::remove_dir_all(&to).unwrap();
    }

    #[test]
    fn an_older_one_is_known() {
        let data = std::env::temp_dir().join(format!("fireshare-old-obs-{:x}", rand::random::<u64>()));
        let old = data.join("obs-1.0");
        std::fs::create_dir_all(&old).unwrap();
        assert!(!outdated(&data), "one that was never finished");
        std::fs::write(old.join(DONE), "").unwrap();
        std::fs::create_dir_all(data.join("pictures")).unwrap();
        assert!(outdated(&data));
        assert_eq!(others(&data), [old]);
        std::fs::create_dir_all(folder(&data)).unwrap();
        std::fs::write(folder(&data).join(DONE), "").unwrap();
        assert!(!outdated(&data));
        // From before the list had a mark: it shares, and there is more to fetch to record.
        assert!(ready(&data) && !complete(&data));
        assert_eq!(download_size(&data, false), download_size(&data, true));
        std::fs::write(folder(&data).join(DONE), list_mark(&manifest().files)).unwrap();
        assert!(complete(&data));
        std::fs::remove_dir_all(&data).unwrap();
    }
}
