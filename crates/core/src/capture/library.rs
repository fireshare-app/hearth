//! The recordings on this PC. The folder is the truth about which there are; `library.json`
//! holds what a file can't say, such as which this app made and which to keep.
use super::clips::Edit;
use super::names;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Session,
    Clip,
}

impl Kind {
    pub fn folder(self) -> &'static str {
        match self { Kind::Session => "sessions", Kind::Clip => "clips" }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub kind: Kind,
    /// The folder it's in, which is the game's name made safe.
    pub folder: String,
    pub file: String,
    pub game: String,
    /// Seconds since 1970, when it was begun.
    pub when: u64,
    #[serde(default)]
    pub seconds: f64,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub marks: Vec<f64>,
    #[serde(default)]
    pub kept: bool,
    /// This app made it. Nothing else is ever deleted to make room.
    #[serde(default)]
    pub made: bool,
    /// Being written, or it was when the app ended.
    #[serde(default)]
    pub open: bool,
    /// The servers it's on.
    #[serde(default)]
    pub on: Vec<On>,
    /// It is to be uploaded, and hasn't been yet.
    #[serde(default)]
    pub send: Option<Send>,
    /// A clip that is still to be made, and of what.
    #[serde(default)]
    pub edit: Option<Edit>,
    /// An instant replay that is still to get the quality of clips.
    #[serde(default)]
    pub todo: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct On {
    pub server: String,
    /// Which video it is there, once that was found.
    pub video: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Send {
    pub server: String,
    /// Someone asked for it, so it goes before what goes by itself.
    pub asked: bool,
    /// Why it isn't on its way, in words. It's tried again unless it was refused.
    #[serde(default)]
    pub why: Option<String>,
    /// The same for the interface, which has something to offer for some.
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub refused: bool,
}

impl Send {
    pub fn to(server: String, asked: bool) -> Send {
        Send { server, asked, why: None, code: None, refused: false }
    }
}

impl Item {
    pub fn is_on(&self, server: &str) -> bool {
        self.on.iter().any(|o| o.server == server)
    }

    /// That server has it now, and nothing more is to be done for that.
    pub fn arrived(&mut self, server: &str) {
        if !self.is_on(server) {
            self.on.push(On { server: server.into(), video: None });
        }
        self.send = self.send.take().filter(|s| s.server != server);
    }

    pub fn title(&self) -> String {
        let name = self.name();
        if self.named() {
            return name.into();
        }
        let game = if self.folder == names::DESKTOP { "Full screen" } else { &self.game };
        match (self.kind, name.split_once(' ')) {
            // An instant replay no one gave a name goes by its game and day.
            (Kind::Clip, Some((day, _))) => format!("{game} {day}"),
            _ => game.into(),
        }
    }

    fn name(&self) -> &str {
        self.file.rsplit_once('.').map_or(self.file.as_str(), |f| f.0)
    }

    /// Whether someone gave it a name, and it doesn't go by when it was made.
    pub fn named(&self) -> bool {
        !names::is_stamp(self.name())
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    next: u64,
    #[serde(default)]
    root: String,
    #[serde(default)]
    items: Vec<Item>,
    /// When each game was last played.
    #[serde(default)]
    played: BTreeMap<String, u64>,
    /// Games that had the screen to themselves, so their window showed nothing.
    #[serde(default)]
    by_screen: Vec<String>,
    /// Games that showed HDR.
    #[serde(default)]
    in_hdr: Vec<String>,
}

/// Puts it on the list or takes it off. Gives back whether that changed anything.
fn set(list: &mut Vec<String>, game: &str, on: bool) -> bool {
    let was = list.iter().any(|g| g == game);
    if on && !was {
        list.push(game.into());
    } else if was && !on {
        list.retain(|g| g != game);
    }
    was != on
}

pub struct Library {
    file: PathBuf,
    root: PathBuf,
    saved: Saved,
}

fn seconds_since_1970(t: std::time::SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub fn now() -> u64 {
    seconds_since_1970(std::time::SystemTime::now())
}

impl Library {
    pub fn open(file: &Path, root: &Path) -> Library {
        let mut saved: Saved = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // One that was edited can't name a place outside its folder.
        saved.items.retain(|i| [&i.folder, &i.file].iter().all(|n| is_name(n)));
        let mut library = Library { file: file.into(), root: root.into(), saved };
        library.look();
        library
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn items(&self) -> &[Item] {
        &self.saved.items
    }

    pub fn get(&self, id: u64) -> Result<&Item> {
        self.saved.items.iter().find(|i| i.id == id).ok_or_else(|| Error::new("gone", "That recording isn't there any more."))
    }

    pub fn path(&self, item: &Item) -> PathBuf {
        self.root.join(item.kind.folder()).join(&item.folder).join(&item.file)
    }

    /// Another folder from now on. What is in the old one stays there.
    pub fn move_to(&mut self, root: &Path) {
        self.root = root.into();
        self.look();
    }

    /// Brings the list in line with the folder: files can be moved, renamed and deleted there.
    pub fn look(&mut self) {
        let root = self.root.to_string_lossy().into_owned();
        if self.saved.root != root {
            self.saved.root = root;
            self.saved.items.clear();
        }
        let mut found = Vec::new();
        for kind in [Kind::Session, Kind::Clip] {
            for folder in std::fs::read_dir(self.root.join(kind.folder())).into_iter().flatten().flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_dir())) {
                let name = folder.file_name().to_string_lossy().into_owned();
                for file in std::fs::read_dir(folder.path()).into_iter().flatten().flatten() {
                    let file_name = file.file_name().to_string_lossy().into_owned();
                    let Ok(about) = file.metadata() else { continue };
                    if !about.is_file() || !file_name.to_ascii_lowercase().ends_with(".mp4") || found.len() >= 50_000 {
                        continue;
                    }
                    found.push((kind, name.clone(), file_name, about.len(), about.modified().map_or(0, seconds_since_1970)));
                }
            }
        }
        let mut old = std::mem::take(&mut self.saved.items);
        for (kind, folder, file, size, changed) in found {
            let known = old.iter().position(|i| i.kind == kind && i.folder == folder && i.file == file).map(|i| old.swap_remove(i));
            let mut item = known.unwrap_or_else(|| {
                self.saved.next += 1;
                Item { id: self.saved.next, kind, game: folder.clone(), folder, file, when: changed, seconds: 0.0, size, marks: vec![], kept: false, made: false, open: false, on: vec![], send: None, edit: None, todo: false }
            });
            if item.size != size || item.seconds == 0.0 {
                item.size = size;
                if !item.open {
                    item.seconds = length(&self.path(&item)).unwrap_or(item.seconds);
                }
            }
            self.saved.items.push(item);
        }
        // One being written may not be there yet.
        self.saved.items.extend(old.into_iter().filter(|i| i.open));
        self.sort();
    }

    fn sort(&mut self) {
        self.saved.items.sort_by_key(|i| std::cmp::Reverse((i.when, i.id)));
    }

    /// Before the first frame is written, so it's known as this app's whatever happens next.
    pub fn begin(&mut self, kind: Kind, game: &str, path: &Path, when: u64) -> u64 {
        self.saved.next += 1;
        let name = |p: Option<&std::ffi::OsStr>| p.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.saved.items.push(Item {
            id: self.saved.next, kind, folder: name(path.parent().and_then(Path::file_name)), file: name(path.file_name()), game: game.into(), when,
            seconds: 0.0, size: 0, marks: vec![], kept: false, made: true, open: true, on: vec![], send: None, edit: None, todo: false,
        });
        self.sort();
        self.save();
        self.saved.next
    }

    /// It's finished, or it never became anything.
    pub fn end(&mut self, id: u64, seconds: f64) -> Option<Item> {
        let i = self.saved.items.iter().position(|i| i.id == id)?;
        let path = self.path(&self.saved.items[i]);
        self.saved.items[i].edit = None;
        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
        if size == 0 {
            let _ = std::fs::remove_file(path);
            self.saved.items.remove(i);
            self.save();
            return None;
        }
        let item = &mut self.saved.items[i];
        (item.open, item.size, item.seconds) = (false, size, seconds);
        let item = item.clone();
        self.save();
        Some(item)
    }

    /// Those that were being written when the app ended without a word.
    pub fn recover(&mut self) -> Vec<Item> {
        let open: Vec<_> = self.saved.items.iter().filter(|i| i.open && i.edit.is_none()).map(|i| (i.id, length(&self.path(i)).unwrap_or(0.0))).collect();
        open.into_iter().filter_map(|(id, seconds)| self.end(id, seconds)).collect()
    }

    pub fn change(&mut self, id: u64, change: impl FnOnce(&mut Item)) -> Result<Item> {
        self.get(id)?;
        let item = self.saved.items.iter_mut().find(|i| i.id == id).ok_or_else(|| Error::new("gone", ""))?;
        change(item);
        let item = item.clone();
        self.save();
        Ok(item)
    }

    pub fn forget(&mut self, id: u64) {
        self.saved.items.retain(|i| i.id != id);
        self.save();
    }

    pub fn played(&self) -> &BTreeMap<String, u64> {
        &self.saved.played
    }

    pub fn play(&mut self, game: &str) {
        self.saved.played.insert(game.into(), now());
        self.save();
    }

    pub fn is_by_screen(&self, game: &str) -> bool {
        self.saved.by_screen.iter().any(|g| g == game)
    }

    pub fn by_screen(&mut self, game: &str, on: bool) {
        if set(&mut self.saved.by_screen, game, on) {
            self.save();
        }
    }

    pub fn is_in_hdr(&self, game: &str) -> bool {
        self.saved.in_hdr.iter().any(|g| g == game)
    }

    pub fn in_hdr(&mut self, game: &str, on: bool) {
        if set(&mut self.saved.in_hdr, game, on) {
            self.save();
        }
    }

    pub fn save(&self) {
        let new = self.file.with_extension("new");
        let _ = self.file.parent().map(std::fs::create_dir_all);
        if std::fs::write(&new, serde_json::to_vec(&self.saved).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&new, &self.file);
        }
    }
}

fn is_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "." && name != ".."
}

/// Where a new recording goes.
pub fn place(root: &Path, kind: Kind, game: &str, name: &str) -> Result<PathBuf> {
    let folder = root.join(kind.folder()).join(names::safe(game));
    std::fs::create_dir_all(&folder).map_err(|_| Error::new("folder", "The recordings folder can't be used. Choose another under Storage."))?;
    Ok(names::free(&folder, &names::safe(name), "mp4"))
}

/// How long an MP4 file is, from its header alone.
pub fn length(path: &Path) -> Option<f64> {
    let mut f = std::fs::File::open(path).ok()?;
    let end = f.metadata().ok()?.len();
    let (mut at, mut inside) = (0u64, end);
    let mut head = [0u8; 16];
    for _ in 0..10_000 {
        if at + 16 > inside {
            return None;
        }
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut head).ok()?;
        let (size, header) = match u32::from_be_bytes(head[..4].try_into().ok()?) {
            0 => (inside - at, 8),
            1 => (u64::from_be_bytes(head[8..].try_into().ok()?), 16),
            n => (n as u64, 8),
        };
        if size < header {
            return None;
        }
        match &head[4..8] {
            b"moov" => (at, inside) = (at + header, (at + size).min(end)),
            b"mvhd" => {
                let mut body = [0u8; 32];
                f.seek(SeekFrom::Start(at + header)).ok()?;
                f.read_exact(&mut body).ok()?;
                let four = |i: usize| u32::from_be_bytes([body[i], body[i + 1], body[i + 2], body[i + 3]]) as u64;
                let (scale, long) = if body[0] == 1 { (four(20), four(24) << 32 | four(28)) } else { (four(12), four(16)) };
                return (scale > 0 && long > 0).then_some(long as f64 / scale as f64);
            }
            _ => at = at.checked_add(size)?,
        }
    }
    None
}

#[cfg(test)]
pub mod testing {
    use super::*;

    pub fn folder(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("fireshare-{name}-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&f).unwrap();
        f
    }

    /// A session this app made, of that many bytes.
    pub fn session(library: &mut Library, game: &str, when: u64, size: usize) -> u64 {
        let path = place(library.root(), Kind::Session, game, &format!("at {when}")).unwrap();
        let id = library.begin(Kind::Session, game, &path, when);
        std::fs::write(path, vec![1; size]).unwrap();
        library.end(id, 60.0).unwrap().id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An MP4 with nothing in it but how long it is: 90 seconds.
    fn mp4() -> Vec<u8> {
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&90_000u32.to_be_bytes());
        let boxed = |kind: &[u8], body: &[u8]| [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat();
        [boxed(b"ftyp", b"isom0000"), boxed(b"mdat", &[7; 50]), boxed(b"moov", &boxed(b"mvhd", &mvhd))].concat()
    }

    #[test]
    fn the_folder_is_the_truth() {
        let data = testing::folder("library");
        let (file, root) = (data.join("library.json"), data.join("videos"));
        let mut l = Library::open(&file, &root);
        assert!(l.items().is_empty());
        let a = testing::session(&mut l, "Valheim", 100, 10);
        let b = testing::session(&mut l, "Elden Ring: Nightreign", 200, 20);
        l.change(a, |i| i.kept = true).unwrap();
        // Put there by hand, with a name that isn't a video beside it.
        std::fs::create_dir_all(root.join("clips/Valheim")).unwrap();
        std::fs::write(root.join("clips/Valheim/mine.MP4"), mp4()).unwrap();
        std::fs::write(root.join("clips/Valheim/notes.txt"), "x").unwrap();
        let mut l = Library::open(&file, &root);
        let mine = l.items().iter().find(|i| i.kind == Kind::Clip).unwrap().clone();
        assert_eq!((mine.made, mine.seconds, mine.game.as_str(), l.items().len()), (false, 90.0, "Valheim", 3));
        assert!(l.get(a).unwrap().kept && l.get(a).unwrap().made);
        assert_eq!((l.get(b).unwrap().game.as_str(), l.get(b).unwrap().folder.as_str()), ("Elden Ring: Nightreign", "Elden Ring - Nightreign"));
        std::fs::remove_file(l.path(l.get(b).unwrap())).unwrap();
        l.look();
        assert_eq!(l.get(b).unwrap_err().code, "gone");
        // Another folder has its own list, and the old one's files stay where they are.
        l.move_to(&data.join("other"));
        assert!(l.items().is_empty() && root.join("clips/Valheim/mine.MP4").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn cut_off_in_the_middle() {
        let data = testing::folder("recover");
        let (file, root) = (data.join("library.json"), data.join("videos"));
        let mut l = Library::open(&file, &root);
        let path = place(&root, Kind::Session, "Valheim", "2026-12-28 20-02-14").unwrap();
        let id = l.begin(Kind::Session, "Valheim", &path, 5);
        let nothing = place(&root, Kind::Session, "Valheim", "2026-12-28 21-00-00").unwrap();
        let never = l.begin(Kind::Session, "Valheim", &nothing, 6);
        std::fs::write(&path, mp4()).unwrap();
        let mut l = Library::open(&file, &root);
        let back = l.recover();
        assert_eq!((back.len(), back[0].id, back[0].made, back[0].open, back[0].seconds), (1, id, true, false, 90.0));
        assert!(l.get(never).is_err());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn an_edited_list_stays_in_its_folder() {
        let data = testing::folder("edited");
        let root = data.join("videos");
        std::fs::write(data.join("library.json"), serde_json::json!({"root": root, "items": [
            {"id": 1, "kind": "session", "folder": "..", "file": "x.mp4", "game": "a", "when": 1, "made": true, "open": true},
            {"id": 2, "kind": "session", "folder": "a", "file": "..\\..\\x.mp4", "game": "a", "when": 1, "made": true, "open": true}]}).to_string()).unwrap();
        assert!(Library::open(&data.join("library.json"), &root).items().is_empty());
        std::fs::write(data.join("library.json"), "not json").unwrap();
        assert!(Library::open(&data.join("library.json"), &root).items().is_empty());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn odd_files_have_no_length() {
        let data = testing::folder("length");
        for (i, bytes) in [vec![], vec![0; 64], b"\0\0\0\x01moov\xff\xff\xff\xff\xff\xff\xff\xff".to_vec(), b"\0\0\0\x04free".repeat(9), mp4()[..70].to_vec()].iter().enumerate() {
            let f = data.join(format!("{i}.mp4"));
            std::fs::write(&f, bytes).unwrap();
            assert_eq!(length(&f), None, "{i}");
        }
        std::fs::remove_dir_all(data).unwrap();
    }
}
