//! A file as it goes to the server and is kept on a PC: encrypted, with a key of its own that is
//! used for nothing else and is only ever inside the message about it.
//!
//! It is XChaCha20-Poly1305 in the STREAM construction, by the aead-stream library, so a part of
//! it can be opened alone. Each piece only opens in its own place and the last one only as the
//! last, so what was changed, cut off, put in another order or swapped for another isn't shown.
use crate::capture::names;
use crate::{Error, Result};
use aead_stream::{NewStream, StreamBE32, StreamPrimitive};
use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD as B64;
use chacha20poly1305::{Key, KeyInit, XChaCha20Poly1305};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const PIECE: u64 = 64 * 1024;
const TAG: u64 = 16;

/// What it takes to open a file, and to know it for the one that was sent.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    key: String,
    nonce: String,
    /// SHA-256 of all that is encrypted.
    hash: String,
    /// How much that is.
    pub sealed: u64,
}

fn damaged() -> Error {
    Error::new("damaged", "This file was damaged on its way.")
}

pub fn disk(e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::StorageFull => Error::new("disk", "There's no room left on the disk."),
        std::io::ErrorKind::NotFound => Error::new("gone", "That file isn't on this PC any more."),
        _ => Error::new("disk", "The file could not be read or saved on this PC."),
    }
}

fn unreadable(_: std::io::Error) -> Error {
    Error::new("file", "That file can't be read. It may have been moved, or another program has it open.")
}

/// Rounded up so that the size says less of what it is, by 12% at most: Padmé, from the paper on
/// PURBs. Not beyond what the server takes, where the file itself isn't.
fn padded(size: u64, most: u64) -> u64 {
    let e = size.max(2).ilog2();
    let free = e.saturating_sub(e.max(1).ilog2() + 1);
    let mask = (1u64 << free) - 1;
    ((size + mask) & !mask).min(most.max(size))
}

/// How long something of this length is once it is encrypted.
fn sealed_size(plain: u64) -> u64 {
    plain + plain.div_ceil(PIECE) * TAG
}

impl Lock {
    fn stream(&self) -> Result<StreamBE32<XChaCha20Poly1305>> {
        let bytes = |text: &str| B64.decode(text).map_err(|_| damaged());
        let key: [u8; 32] = bytes(&self.key)?.try_into().map_err(|_| damaged())?;
        let nonce: [u8; 19] = bytes(&self.nonce)?.try_into().map_err(|_| damaged())?;
        Ok(StreamBE32::from_aead(XChaCha20Poly1305::new(&Key::from(key)), &nonce.into()))
    }

    /// How much is in it, with what it was filled up with.
    fn plain(&self) -> u64 {
        self.sealed - self.sealed.div_ceil(PIECE + TAG) * TAG
    }

    /// Whether this can be the lock of a file of that size at all. Someone else wrote it.
    pub fn is_good(&self, size: u64) -> bool {
        let last = self.sealed % (PIECE + TAG);
        self.stream().is_ok() && B64.decode(&self.hash).is_ok_and(|h| h.len() == 32) && size > 0
            && self.sealed.div_ceil(PIECE + TAG) <= u64::from(u32::MAX) && (last == 0 || last > TAG) && self.sealed > TAG && size <= self.plain()
    }

    /// Whether the file is the one that was sent, all of it.
    pub fn fits(&self, file: &Path) -> Result<bool> {
        let mut file = File::open(file).map_err(disk)?;
        if file.metadata().map_err(disk)?.len() != self.sealed {
            return Ok(false);
        }
        let mut hash = Sha256::new();
        std::io::copy(&mut file, &mut hash).map_err(disk)?;
        Ok(B64.encode(hash.finalize()) == self.hash)
    }

    /// Bytes `from` up to `to` of what is inside, opened in memory.
    pub fn read(&self, file: &Path, from: u64, to: u64) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(to.saturating_sub(from) as usize);
        self.pieces(file, from, to, |bytes| {
            out.extend_from_slice(bytes);
            Ok(())
        })?;
        Ok(out)
    }

    /// Writes the file as it was before it was encrypted.
    pub fn open(&self, file: &Path, size: u64, to: &mut File) -> Result<()> {
        let mut to = BufWriter::with_capacity(1024 * 1024, to);
        self.pieces(file, 0, size, |bytes| to.write_all(bytes).map_err(disk))?;
        to.flush().map_err(disk)
    }

    fn pieces(&self, file: &Path, from: u64, to: u64, mut each: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let (stream, plain) = (self.stream()?, self.plain());
        if from >= to || to > plain {
            return Err(Error::new("range", "That part can't be asked for."));
        }
        let (first, last, end) = (from / PIECE, (to - 1) / PIECE, (plain - 1) / PIECE);
        let mut file = BufReader::with_capacity(1024 * 1024, File::open(file).map_err(disk)?);
        file.seek(SeekFrom::Start(first * (PIECE + TAG))).map_err(disk)?;
        let mut sealed = Vec::new();
        for n in first..=last {
            sealed.clear();
            (&mut file).take(PIECE + TAG).read_to_end(&mut sealed).map_err(disk)?;
            let place = u32::try_from(n).map_err(|_| damaged())?;
            let opened = stream.decrypt(place, n == end, sealed.as_slice()).map_err(|_| damaged())?;
            let at = n * PIECE;
            let (a, b) = (from.max(at) - at, to.min(at + PIECE) - at);
            each(opened.get(a as usize..b as usize).ok_or_else(damaged)?)?;
        }
        Ok(())
    }
}

/// Encrypts a file someone chose into `to`, with a new key. `most` is the most the server takes.
/// Stops, and leaves nothing, once `stop` is set.
pub fn lock(file: &Path, size: u64, most: u64, to: &Path, stop: &AtomicBool) -> Result<Lock> {
    let done = seal(file, size, most, to, stop);
    if done.is_err() {
        let _ = std::fs::remove_file(to);
    }
    done
}

fn seal(file: &Path, size: u64, most: u64, to: &Path, stop: &AtomicBool) -> Result<Lock> {
    let changed = || Error::new("changed", "The file changed while it was being sent. If it's still being recorded, wait until it's done.");
    let mut from = File::open(file).map_err(unreadable)?;
    let before = from.metadata().map_err(unreadable)?;
    if before.len() != size {
        return Err(changed());
    }
    let (key, nonce): ([u8; 32], [u8; 19]) = (rand::random(), rand::random());
    let plain = padded(size, most);
    let mut lock = Lock { key: B64.encode(key), nonce: B64.encode(nonce), hash: String::new(), sealed: sealed_size(plain) };
    let stream = lock.stream()?;
    let mut out = BufWriter::with_capacity(1024 * 1024, File::create(to).map_err(disk)?);
    let mut hash = Sha256::new();
    let mut piece = Vec::with_capacity(PIECE as usize);
    let pieces = plain.div_ceil(PIECE);
    for n in 0..pieces {
        if stop.load(Ordering::Relaxed) {
            return Err(Error::new("stopped", "Stopped."));
        }
        let wanted = PIECE.min(plain - n * PIECE);
        piece.clear();
        (&mut from).take(wanted).read_to_end(&mut piece).map_err(unreadable)?;
        // Nothing but what it is filled up with may be missing.
        if ((n * PIECE) + piece.len() as u64) < size.min(n * PIECE + wanted) {
            return Err(changed());
        }
        piece.resize(wanted as usize, 0);
        let place = u32::try_from(n).map_err(|_| Error::new("file", "That file is too large."))?;
        let sealed = stream.encrypt(place, n + 1 == pieces, piece.as_slice()).map_err(|_| Error::new("private", "The file could not be encrypted."))?;
        hash.update(&sealed);
        out.write_all(&sealed).map_err(disk)?;
    }
    let after = std::fs::metadata(file).map_err(unreadable)?;
    if after.len() != size || after.modified().ok() != before.modified().ok() {
        return Err(changed());
    }
    out.into_inner().map_err(|e| disk(e.into_error()))?.sync_all().map_err(disk)?;
    lock.hash = B64.encode(hash.finalize());
    Ok(lock)
}

/// How much of the start of a file `kind` looks at.
pub const START: u64 = 64;

/// What a file is, by what is in it and never by what it is called. Only what the app shows.
pub fn kind(start: &[u8]) -> Option<&'static str> {
    let brand = |b: &[u8]| start.get(4..8) == Some(b"ftyp") && start.get(8..12) == Some(b);
    if start.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if start.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if start.starts_with(b"GIF87a") || start.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if brand(b"avif") || brand(b"avis") {
        Some("image/avif")
    } else if [b"isom", b"iso2", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1", b"M4V ", b"qt  "].iter().any(|b| brand(*b)) {
        Some("video/mp4")
    } else if start.starts_with(b"\x1a\x45\xdf\xa3") && start.windows(4).any(|w| w == b"webm") {
        Some("video/webm")
    } else {
        None
    }
}

/// A name as it is shown, which someone else chose: on one line, and read in the order it is written.
pub fn shown(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')).take(200).collect();
    let name = name.trim();
    if name.is_empty() { "file".into() } else { name.into() }
}

/// Its name and extension on this PC, which can lead nowhere else.
pub fn parts(name: &str) -> (String, String) {
    let (stem, extension) = match name.trim_end_matches([' ', '.']).rsplit_once('.') {
        Some((stem, e)) if (1..=16).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()) => (stem, e),
        _ => (name, ""),
    };
    (if stem.trim_matches([' ', '.']).is_empty() { "file".into() } else { names::safe(stem) }, extension.into())
}

/// Saves it in the folder under its own name, or one like it that isn't taken.
pub fn save(lock: &Lock, file: &Path, name: &str, size: u64, folder: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(folder).map_err(disk)?;
    let (stem, extension) = parts(name);
    let part = names::free(folder, &stem, "part");
    let saved = (|| {
        let mut to = File::options().write(true).create_new(true).open(&part).map_err(disk)?;
        lock.open(file, size, &mut to)?;
        to.sync_all().map_err(disk)?;
        drop(to);
        from_elsewhere(&part);
        let done = names::free(folder, &stem, &extension);
        std::fs::rename(&part, &done).map_err(disk).map(|()| done)
    })();
    if saved.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    saved
}

/// As browsers mark what they save, so that Windows asks before it runs a program from
/// someone. A disk that can't hold the mark goes without.
fn from_elsewhere(file: &Path) {
    #[cfg(windows)]
    {
        let mut place = file.as_os_str().to_owned();
        place.push(":Zone.Identifier");
        let _ = std::fs::write(place, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    #[cfg(not(windows))]
    let _ = file;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Folder {
            let folder = std::env::temp_dir().join(format!("hearth-files-{:x}", rand::random::<u64>()));
            std::fs::create_dir_all(&folder).unwrap();
            Folder(folder)
        }
        fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let file = self.0.join(name);
            std::fs::write(&file, bytes).unwrap();
            file
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const MOST: u64 = 100 * 1024 * 1024;

    fn sealed(home: &Folder, bytes: &[u8]) -> (Lock, PathBuf) {
        let (file, to) = (home.put("plain", bytes), home.0.join("sealed"));
        (lock(&file, bytes.len() as u64, MOST, &to, &AtomicBool::new(false)).unwrap(), to)
    }

    #[test]
    fn there_and_back() {
        let home = Folder::new();
        for size in [1, 100, PIECE as usize - 1, PIECE as usize, PIECE as usize + 1, 300_000, 4 * PIECE as usize] {
            let bytes: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
            let (lock, to) = sealed(&home, &bytes);
            assert!(lock.is_good(size as u64) && lock.fits(&to).unwrap(), "{size}");
            assert_eq!(std::fs::metadata(&to).unwrap().len(), lock.sealed);
            assert!(lock.read(&to, 0, size as u64).unwrap() == bytes, "{size}");
            let (a, b) = (size / 3, size.div_ceil(2));
            assert!(lock.read(&to, a as u64, b as u64).unwrap() == bytes[a..b], "{size}");
            assert!(lock.read(&to, 0, lock.plain() + 1).is_err());
        }
    }

    #[test]
    fn nothing_of_it_can_be_seen() {
        let home = Folder::new();
        let bytes = b"a secret ".repeat(20_000);
        let (one, to) = sealed(&home, &bytes);
        let first = std::fs::read(&to).unwrap();
        assert!(!first.windows(8).any(|w| w == b"a secret"));
        // The same file again is another key and other bytes.
        let (two, to) = sealed(&home, &bytes);
        assert!(one.key != two.key && one.nonce != two.nonce && first != std::fs::read(&to).unwrap());
        assert!(two.read(&home.put("one", &first), 0, 10).is_err());
    }

    #[test]
    fn what_was_changed_on_the_way_doesnt_open() {
        let home = Folder::new();
        let bytes: Vec<u8> = (0..4 * PIECE as usize).map(|i| (i / 7) as u8).collect();
        let (lock, to) = sealed(&home, &bytes);
        let (good, one) = (std::fs::read(&to).unwrap(), (PIECE + TAG) as usize);
        let whole = |b: &[u8]| {
            let file = home.put("bad", b);
            (lock.fits(&file).unwrap(), lock.read(&file, 0, bytes.len() as u64).is_ok())
        };
        assert_eq!(whole(&good), (true, true));
        let mut flipped = good.clone();
        flipped[one + 5] ^= 1;
        let swapped = [&good[one..2 * one], &good[..one], &good[2 * one..]].concat();
        let twice = [&good[..one], &good[..one], &good[2 * one..]].concat();
        for bad in [&flipped, &swapped, &twice, &good[..3 * one].to_vec(), &good[..good.len() - 1].to_vec(), &vec![]] {
            assert_eq!(whole(bad), (false, false));
        }
        // Cut where a piece ends, and said to be that long: its last piece isn't the last.
        let short = Lock { sealed: 3 * one as u64, ..lock.clone() };
        assert!(short.read(&home.put("short", &good[..3 * one]), 0, 3 * PIECE).is_err());
    }

    #[test]
    fn a_lock_someone_made_up() {
        let home = Folder::new();
        let (lock, _) = sealed(&home, &[1; 1000]);
        assert!(lock.is_good(1000) && !lock.is_good(0) && !lock.is_good(5000));
        for bad in [Lock { key: "x".into(), ..lock.clone() }, Lock { nonce: B64.encode([1; 24]), ..lock.clone() }, Lock { hash: String::new(), ..lock.clone() },
                    Lock { sealed: 0, ..lock.clone() }, Lock { sealed: TAG, ..lock.clone() }, Lock { sealed: PIECE + TAG + 5, ..lock.clone() }, Lock { sealed: u64::MAX, ..lock.clone() }] {
            assert!(!bad.is_good(1), "{}", bad.sealed);
        }
    }

    #[test]
    fn sizes_say_less() {
        assert_eq!((padded(1, MOST), padded(9, MOST), padded(1000, MOST)), (1, 10, 1024));
        for size in [3, 77, 5000, 65_537, 1_234_567, 98_765_432] {
            let p = padded(size, MOST);
            assert!(p >= size && p as f64 <= size as f64 * 1.12, "{size} {p}");
        }
        // The largest the server takes still goes.
        assert_eq!((padded(MOST - 1, MOST), padded(MOST, MOST)), (MOST, MOST));
    }

    #[test]
    fn a_file_that_changes_or_isnt_wanted() {
        let home = Folder::new();
        let (file, to) = (home.put("a", &[1; 1000]), home.0.join("to"));
        assert_eq!(lock(&file, 999, MOST, &to, &AtomicBool::new(false)).err().unwrap().code, "changed");
        assert_eq!(lock(&file, 1000, MOST, &to, &AtomicBool::new(true)).err().unwrap().code, "stopped");
        assert_eq!(lock(&home.0.join("no"), 1000, MOST, &to, &AtomicBool::new(false)).err().unwrap().code, "file");
        assert!(!to.exists());
    }

    #[test]
    fn what_a_file_is() {
        assert_eq!(kind(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(kind(b"\0\0\0\x20ftypisom\0\0"), Some("video/mp4"));
        assert_eq!(kind(b"\x1a\x45\xdf\xa3\x9f\x42\x82\x84webm"), Some("video/webm"));
        for no in [&b"<svg xmlns="[..], b"<!doctype html>", b"MZ\x90\0", b"%PDF-1.7", b"", b"\0\0\0\x20ftypheic", b"\x1a\x45\xdf\xa3matroska", b"RIFF1234WAVE"] {
            assert_eq!(kind(no), None);
        }
    }

    #[test]
    fn names_from_someone_else() {
        assert_eq!(shown("a\u{202e}gpj.exe\n"), "agpj.exe");
        assert_eq!(shown(" \0"), "file");
        for (name, stem, extension) in [("holiday.mp4", "holiday", "mp4"), ("..\\..\\evil.exe", "evil", "exe"), ("C:\\Windows\\x.dll", "C - Windows x", "dll"), (".gitignore", "file", "gitignore"),
                                        ("no extension", "no extension", ""), ("a.b c", "a.b c", ""), ("nul.txt", "nul (game)", "txt"), ("x.exe. .", "x", "exe"), ("a:b.txt:stream", "a -b.txt -stream", "")] {
            assert_eq!(parts(name), (stem.into(), extension.into()), "{name:?}");
        }
    }

    #[test]
    fn saved_without_taking_anothers_place() {
        let home = Folder::new();
        let (lock, to) = sealed(&home, b"MZ a program");
        let downloads = home.0.join("downloads");
        for want in ["setup.exe", "setup (2).exe"] {
            let saved = save(&lock, &to, "../setup.exe", 12, &downloads).unwrap();
            assert_eq!(saved, downloads.join(want));
            assert_eq!(std::fs::read(&saved).unwrap(), b"MZ a program");
            #[cfg(windows)]
            assert!(std::fs::read_to_string(format!("{}:Zone.Identifier", saved.display())).unwrap().contains("ZoneId=3"));
        }
        assert_eq!(save(&lock, &to, "README", 12, &downloads).unwrap(), downloads.join("README"));
        // What doesn't open leaves nothing.
        let bad = home.put("bad", &[0; 100]);
        assert!(save(&lock, &bad, "x.txt", 12, &downloads).is_err());
        assert_eq!(std::fs::read_dir(&downloads).unwrap().count(), 3);
    }
}
