//! Saving a server's clip or picture on this PC, as it was uploaded. A dropped connection goes on
//! from where it was.
use crate::api::Api;
use crate::capture::names;
use crate::{Error, Result, media, net, upload};
use futures_util::StreamExt;
use reqwest::StatusCode;
use reqwest::header;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// How often in a row it may get nowhere.
const TRIES: u32 = 5;

#[derive(Debug, Clone, Deserialize)]
pub struct Wanted {
    #[serde(rename = "type")]
    pub kind: upload::Kind,
    pub id: String,
    #[serde(default)]
    pub title: String,
    pub extension: String,
}

impl Wanted {
    /// The type of file, which is never one that Windows would run: a server says what it is.
    fn extension(&self) -> Result<String> {
        let extension = self.extension.trim_start_matches('.').to_ascii_lowercase();
        let known = match self.kind { upload::Kind::Video => &upload::VIDEOS[..], upload::Kind::Image => &upload::IMAGES[..] };
        if known.contains(&extension.as_str()) { Ok(extension) } else { Err(Error::new("type", "The app can't save that kind of file.")) }
    }

    fn place(&self) -> Result<String> {
        self.extension()?;
        if self.id.is_empty() || self.id.len() > 64 || !self.id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) {
            return Err(Error::new("path", "That isn't a picture or a video."));
        }
        Ok(match self.kind {
            // As the server has it, which may say it in capitals.
            upload::Kind::Video => format!("/_content/video/{}.{}", self.id, self.extension.trim_start_matches('.')),
            upload::Kind::Image => format!("/api/image/original?id={}", self.id),
        })
    }

    pub fn name(&self) -> String {
        names::safe(if self.title.trim().is_empty() { &self.id } else { &self.title })
    }
}

/// A file that isn't whole yet, and goes away unless it gets there.
struct Unfinished(Option<PathBuf>);

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn disk(e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::StorageFull => Error::new("disk", "There's no room left on the disk."),
        _ => Error::new("disk", "It could not be saved in your Downloads folder."),
    }
}

fn cut() -> Error {
    Error::new("offline", "The download was cut off. Try again.")
}

/// Where an answer to "from here on" begins, and how large all of it is.
fn stretch(said: &str) -> Option<(u64, u64)> {
    let (range, size) = said.trim().strip_prefix("bytes ")?.split_once('/')?;
    Some((range.split_once('-')?.0.parse().ok()?, size.parse().ok()?))
}

/// Saves it in the folder, under its title, and says where. `progress` is told how much there is,
/// and of how much, where the server says.
pub async fn save(api: &Api, token: &str, wanted: &Wanted, folder: &Path, progress: impl Fn(u64, Option<u64>)) -> Result<PathBuf> {
    let (place, name, extension) = (wanted.place()?, wanted.name(), wanted.extension()?);
    tokio::fs::create_dir_all(folder).await.map_err(disk)?;
    let part = names::free(folder, &name, &format!("{extension}.part"));
    let mut file = tokio::fs::OpenOptions::new().write(true).create_new(true).open(&part).await.map_err(disk)?;
    let mut unfinished = Unfinished(Some(part.clone()));

    let (mut have, mut size, mut mark, mut tries) = (0u64, None::<u64>, None::<String>, 0);
    loop {
        let before = have;
        let result = async {
            let response = media::open(api, token, &place, (have > 0).then_some(have), mark.as_deref()).await?;
            let goes_on = response.status() == StatusCode::PARTIAL_CONTENT;
            let said = response.headers().get(header::CONTENT_RANGE).and_then(|v| v.to_str().ok()).and_then(stretch);
            if goes_on && said.is_none_or(|(from, all)| from != have || size.is_some_and(|s| s != all)) {
                return Err(Error::new("server", "The server answered with something the app doesn't understand."));
            }
            if !goes_on {
                // All of it again: the server doesn't do parts, or the file changed.
                if have > 0 {
                    file.set_len(0).await.map_err(disk)?;
                    tokio::io::AsyncSeekExt::rewind(&mut file).await.map_err(disk)?;
                    have = 0;
                }
                size = response.content_length();
                mark = response.headers().get(header::ETAG).and_then(|v| v.to_str().ok()).filter(|e| !e.starts_with("W/")).map(str::to_string);
            }
            progress(have, size);
            let mut parts = response.bytes_stream();
            while let Some(part) = parts.next().await {
                let part = part.map_err(net::failed)?;
                file.write_all(&part).await.map_err(disk)?;
                have += part.len() as u64;
                progress(have, size);
            }
            if size.is_some_and(|s| have < s) { Err(cut()) } else { Ok(()) }
        }.await;
        match result {
            Ok(()) => break,
            Err(e) if e.code != "offline" => return Err(e),
            // The first answer says whether there is a server at all.
            Err(e) if have == 0 => return Err(e),
            Err(_) => {
                // What is written has to be counted right to go on after it.
                file.flush().await.map_err(disk)?;
                tries = if have > before { 1 } else { tries + 1 };
                if tries > TRIES {
                    return Err(cut());
                }
                tokio::time::sleep(Duration::from_secs(u64::from(tries))).await;
            }
        }
    }
    file.flush().await.map_err(disk)?;
    file.sync_all().await.map_err(disk)?;
    drop(file);
    let done = names::free(folder, &name, &extension);
    tokio::fs::rename(&part, &done).await.map_err(disk)?;
    unfinished.0 = None;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::Address;
    use std::sync::Arc;
    use std::sync::Mutex;
    use tokio::io::AsyncReadExt;

    fn wanted(kind: upload::Kind, id: &str, title: &str, extension: &str) -> Wanted {
        Wanted { kind, id: id.into(), title: title.into(), extension: extension.into() }
    }

    #[test]
    fn what_can_be_saved() {
        use upload::Kind::{Image, Video};
        assert_eq!(wanted(Video, "a-1_b", "", ".MP4").place().unwrap(), "/_content/video/a-1_b.MP4");
        assert_eq!(wanted(Image, "a1", "", ".png").place().unwrap(), "/api/image/original?id=a1");
        for (kind, id, extension) in [(Video, "a1", ".exe"), (Video, "a1", ".mp4/../x"), (Video, "a1", ""), (Image, "a1", ".svg"), (Image, "a1", ".mp4"),
                                      (Video, "../a", ".mp4"), (Image, "a&b=c", ".png"), (Image, "", ".png")] {
            assert!(wanted(kind, id, "", extension).place().is_err(), "{id:?} {extension:?}");
        }
        assert_eq!(wanted(Video, "a1", " ", ".mp4").name(), "a1");
        assert!(!wanted(Video, "a1", "..\\..\\evil", ".mp4").name().contains(['\\', '/']));
    }

    /// Answers with these, one connection each, and keeps what it was asked.
    async fn server(answers: Vec<String>) -> (Api, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = Api::new(Address::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap()).unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let heard = asked.clone();
        tokio::spawn(async move {
            for answer in answers {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut buf = vec![0; 16 * 1024];
                let n = s.read(&mut buf).await.unwrap_or(0);
                heard.lock().unwrap().push(String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase());
                let _ = s.write_all(answer.as_bytes()).await;
                let _ = s.shutdown().await;
            }
        });
        (api, asked)
    }

    fn folder() -> PathBuf {
        std::env::temp_dir().join(format!("fireshare-download-{:x}", rand::random::<u64>()))
    }

    const WHOLE: &str = "HTTP/1.1 200 OK\r\ncontent-type: video/mp4\r\netag: \"1\"\r\ncontent-length: 10\r\nconnection: close\r\n\r\n";

    #[tokio::test]
    async fn goes_on_after_a_cut() {
        let (api, asked) = server(vec![
            format!("{WHOLE}0123"),
            "HTTP/1.1 206 Partial Content\r\ncontent-type: video/mp4\r\ncontent-range: bytes 4-9/10\r\ncontent-length: 6\r\nconnection: close\r\n\r\n456789".into(),
            format!("{WHOLE}0123456789"),
        ]).await;
        let (folder, clip) = (folder(), wanted(upload::Kind::Video, "a1", "Ace: the clutch", ".mp4"));
        let last = Mutex::new((0, None));
        let first = save(&api, "t", &clip, &folder, |have, size| *last.lock().unwrap() = (have, size)).await.unwrap();
        assert_eq!((first.file_name().unwrap().to_str().unwrap(), std::fs::read(&first).unwrap().as_slice()), ("Ace - the clutch.mp4", b"0123456789".as_slice()));
        assert_eq!(*last.lock().unwrap(), (10, Some(10)));
        let asked_again = asked.lock().unwrap()[1].clone();
        assert!(asked_again.contains("range: bytes=4-") && asked_again.contains("if-range: \"1\""), "{asked_again}");
        // Again, beside the first and not over it.
        let second = save(&api, "t", &clip, &folder, |_, _| ()).await.unwrap();
        assert_eq!(second.file_name().unwrap(), "Ace - the clutch (2).mp4");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn a_picture() {
        let (api, asked) = server(vec!["HTTP/1.1 200 OK\r\ncontent-type: image/png\r\ncontent-length: 3\r\nconnection: close\r\n\r\nabc".into()]).await;
        let folder = folder();
        let file = save(&api, "t", &wanted(upload::Kind::Image, "a1", "", ".png"), &folder, |_, _| ()).await.unwrap();
        assert_eq!((file.file_name().unwrap().to_str().unwrap(), std::fs::read(&file).unwrap().as_slice()), ("a1.png", b"abc".as_slice()));
        let asked = asked.lock().unwrap()[0].clone();
        assert!(asked.starts_with("get /api/image/original?id=a1 ") && asked.contains("authorization: bearer t"), "{asked}");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn starts_again_when_it_must() {
        let (api, _) = server(vec![format!("{WHOLE}01"), format!("{WHOLE}abcdefghij")]).await;
        let folder = folder();
        let file = save(&api, "t", &wanted(upload::Kind::Video, "a1", "x", ".mp4"), &folder, |_, _| ()).await.unwrap();
        assert_eq!(std::fs::read(file).unwrap(), b"abcdefghij");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn leaves_nothing_behind() {
        let page = "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: 2\r\nconnection: close\r\n\r\nhi";
        let gone = "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
        let (api, _) = server(vec![page.into(), gone.into()]).await;
        let (folder, clip) = (folder(), wanted(upload::Kind::Video, "a1", "x", ".mp4"));
        for code in ["type", "gone"] {
            assert_eq!(save(&api, "t", &clip, &folder, |_, _| ()).await.unwrap_err().code, code);
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
