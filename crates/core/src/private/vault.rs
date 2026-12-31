//! What this PC keeps for one account's private messages: its own keys, those of the people it
//! writes to, and the conversations. All of what is said, and every secret, is encrypted in the
//! file with a key from the system's credential store.
//!
//! Whom to trust is decided here, and by nothing the server says. The first PC of someone's that
//! is seen is taken as theirs, and each one that such a PC signed for. Any other waits for the
//! person at this PC to decide, and until then gets nothing that is written here.
use super::files::{self, Lock};
use super::keys;
use crate::{Error, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD as B64;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use vodozemac::Curve25519PublicKey;
use vodozemac::olm::{Account, AccountPickle, OlmMessage, Session, SessionConfig, SessionPickle};

/// Messages are made this much longer, or up to it, so their length says less of what is in them.
const STEP: usize = 256;
/// Conversations a PC keeps going with another. More than one happens when both begin at once.
const SESSIONS: i64 = 5;
pub const PAGE: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Someone compared codes.
    Verified,
    Known,
    /// Turned up without another's word for it, and nobody has decided yet.
    New,
    LeftOut,
}

impl Trust {
    pub fn name(self) -> &'static str {
        match self { Trust::Verified => "verified", Trust::Known => "known", Trust::New => "new", Trust::LeftOut => "left_out" }
    }
    fn parse(s: &str) -> Trust {
        match s { "verified" => Trust::Verified, "known" => Trust::Known, "left_out" => Trust::LeftOut, _ => Trust::New }
    }
    pub fn is_good(self) -> bool {
        matches!(self, Trust::Verified | Trust::Known)
    }
}

/// A PC of someone's, as the server lists it and its keys say.
#[derive(Debug, Clone)]
pub struct Pc {
    pub user: u64,
    /// The server's number for it.
    pub id: u64,
    pub ed: String,
    pub curve: String,
    pub trust: Trust,
    /// Not on the server's list any more.
    pub gone: bool,
    /// Which PCs signed that this one is the same person's.
    pub says: BTreeSet<String>,
    pub at: i64,
}

#[derive(Deserialize)]
struct Listed { id: u64, curve: String, ed: String, sig: String, #[serde(default)] approvals: Vec<Approval> }
#[derive(Deserialize)]
struct Approval { by: String, sig: String }
#[derive(Deserialize)]
struct OneTime { id: String, key: String, sig: String }

/// What is inside an encrypted message.
#[derive(Serialize, Deserialize)]
struct Inside {
    /// Whose PC it is from, and which one it is for: only that one takes it.
    user: u64, from: String, to: String,
    /// The account the conversation is with, for the one who sent it.
    with: u64,
    id: String, at: i64,
    /// "text", or "again": nothing to show, only a new beginning.
    is: String,
    #[serde(default)]
    text: String,
    /// It is about this file, and then `text` is for an app from before there were any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<InFile>,
    #[serde(default)]
    pad: String,
}

/// A file, as a message has it: all that the server isn't told.
#[derive(Clone, Serialize, Deserialize)]
struct InFile { name: String, size: u64, lock: Lock }

/// A file that was sent or came, and how far it is.
pub struct Parcel {
    pub n: i64,
    pub uid: String,
    pub with: u64,
    /// Sent from this PC.
    pub own: bool,
    /// One's own: "new" before it is encrypted, "ready", and "up" once the server has all of it.
    /// Another's: "ask" where someone has to say that they want it, "wanted", "here", "bad" when it
    /// didn't arrive as it was sent, "gone", and "none" for one that never was for this PC.
    /// Either: "removed".
    pub is: String,
    /// The encrypted file on this PC.
    pub place: PathBuf,
    /// The server's name for it, or nothing.
    pub up: String,
    pub name: String,
    pub size: u64,
    pub kind: Option<String>,
    pub lock: Option<Lock>,
}

/// What is left to see to once a message with a file is deleted.
pub struct Dropped { pub n: i64, pub own: bool, pub up: String, pub place: PathBuf }

#[derive(Debug, Clone, Deserialize)]
pub struct Mail {
    pub n: u64, pub id: String, pub user: u64, pub device: u64, pub kind: u64, pub body: String,
    /// The server's name for the file that goes with it.
    #[serde(default)]
    pub file: Option<String>,
}

/// What a copy of a message turned out to be.
#[derive(Debug)]
pub enum Got {
    /// Row `n`, in the conversation with `with`. `mine`: written on another of one's own PCs.
    Message { with: u64, n: i64, mine: bool },
    /// It was here already, or there is nothing to show.
    Nothing,
    /// It can't be opened. The PC it came from is told to begin again, where that is known.
    Broken { user: u64, pc: Option<Pc> },
}

pub struct Vault {
    db: Connection,
    cipher: XChaCha20Poly1305,
    /// What the encrypted files beside this one begin with.
    beside: PathBuf,
    pub me: u64,
    account: Account,
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

fn broken<E: std::fmt::Display>(e: E) -> Error {
    Error::new("private", format!("Your private messages on this PC could not be read or saved: {e}"))
}

pub fn is_uid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// What an app shows that knows no files.
fn without_files(name: &str, size: u64) -> String {
    let size = match size { 0..1024 => format!("{size} bytes"), 1024..1_048_576 => format!("{} KB", size / 1024), _ => format!("{} MB", size / 1_048_576) };
    format!("Sent a file: {name} ({size}). Update Hearth to get files.")
}

fn part_of(place: &Path) -> PathBuf {
    place.with_extension("part")
}

impl Parcel {
    /// Where it is until all of it is here.
    pub fn part(&self) -> PathBuf {
        part_of(&self.place)
    }
}

impl Dropped {
    pub fn clear(&self) {
        for place in [&self.place, &part_of(&self.place)] {
            let _ = std::fs::remove_file(place);
        }
    }
}

impl Vault {
    pub fn open(file: &Path, key: &[u8; 32], me: u64) -> Result<Vault> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(broken)?;
        }
        let db = Connection::open(file).map_err(broken)?;
        // What is deleted is overwritten, and what was saved is on the disk before anything is
        // sent: keys that came back after a crash would be used twice.
        db.execute_batch("PRAGMA secure_delete = ON; PRAGMA synchronous = FULL; PRAGMA foreign_keys = OFF;
            CREATE TABLE IF NOT EXISTS kept (name TEXT PRIMARY KEY, sealed BLOB NOT NULL);
            CREATE TABLE IF NOT EXISTS session (n INTEGER PRIMARY KEY AUTOINCREMENT, curve TEXT NOT NULL, used INTEGER NOT NULL, sealed BLOB NOT NULL);
            CREATE INDEX IF NOT EXISTS session_curve ON session (curve, used);
            CREATE TABLE IF NOT EXISTS pc (user INTEGER NOT NULL, ed TEXT NOT NULL, curve TEXT NOT NULL, id INTEGER NOT NULL, trust TEXT NOT NULL,
                gone INTEGER NOT NULL, says TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (user, ed));
            CREATE TABLE IF NOT EXISTS person (user INTEGER PRIMARY KEY, sealed BLOB NOT NULL, read INTEGER NOT NULL DEFAULT 0,
                muted INTEGER NOT NULL DEFAULT 0, verified INTEGER);
            CREATE TABLE IF NOT EXISTS message (n INTEGER PRIMARY KEY AUTOINCREMENT, user INTEGER NOT NULL, uid TEXT NOT NULL, pc TEXT NOT NULL,
                mine INTEGER NOT NULL, at INTEGER NOT NULL, state TEXT NOT NULL, sealed BLOB NOT NULL, UNIQUE (pc, uid));
            CREATE INDEX IF NOT EXISTS message_user ON message (user, n);
            CREATE TABLE IF NOT EXISTS copy (uid TEXT NOT NULL, pc INTEGER NOT NULL, own INTEGER NOT NULL, state TEXT NOT NULL, PRIMARY KEY (uid, pc));
            CREATE TABLE IF NOT EXISTS seen (pc TEXT NOT NULL, uid TEXT NOT NULL, PRIMARY KEY (pc, uid));
            CREATE TABLE IF NOT EXISTS file (n INTEGER PRIMARY KEY, name TEXT NOT NULL, state TEXT NOT NULL, up TEXT NOT NULL DEFAULT '', why TEXT);
            CREATE TABLE IF NOT EXISTS let_go (up TEXT PRIMARY KEY);")
            .map_err(broken)?;
        let cipher = XChaCha20Poly1305::new(&Key::from(*key));
        let mut vault = Vault { db, cipher, beside: file.with_extension(""), me, account: Account::new() };
        match vault.kept::<AccountPickle>("account")? {
            Some(pickle) => vault.account = Account::from_pickle(pickle),
            None => vault.save_account()?,
        }
        Ok(vault)
    }

    // -- sealing --------------------------------------------------------------------------------

    fn seal(&self, what: &str, plain: &[u8]) -> Result<Vec<u8>> {
        let nonce: [u8; 24] = rand::random();
        let sealed = self.cipher.encrypt(&XNonce::from(nonce), Payload { msg: plain, aad: what.as_bytes() }).map_err(|_| broken("it could not be encrypted"))?;
        Ok([&nonce[..], &sealed].concat())
    }

    fn unseal(&self, what: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        let bad = || broken("the key for them isn't the right one");
        let (nonce, rest) = sealed.split_first_chunk::<24>().ok_or_else(bad)?;
        self.cipher.decrypt(&XNonce::from(*nonce), Payload { msg: rest, aad: what.as_bytes() }).map_err(|_| bad())
    }

    fn seal_json(&self, what: &str, v: &impl Serialize) -> Result<Vec<u8>> {
        self.seal(what, &serde_json::to_vec(v).map_err(broken)?)
    }

    fn unseal_json<T: serde::de::DeserializeOwned>(&self, what: &str, sealed: &[u8]) -> Result<T> {
        serde_json::from_slice(&self.unseal(what, sealed)?).map_err(broken)
    }

    fn kept<T: serde::de::DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let sealed: Option<Vec<u8>> = self.db.query_row("SELECT sealed FROM kept WHERE name = ?", [name], |r| r.get(0)).optional().map_err(broken)?;
        sealed.map(|s| self.unseal_json(name, &s)).transpose()
    }

    fn keep(&self, name: &str, v: &impl Serialize) -> Result<()> {
        let sealed = self.seal_json(name, v)?;
        self.db.execute("INSERT INTO kept VALUES (?1, ?2) ON CONFLICT (name) DO UPDATE SET sealed = ?2", params![name, sealed]).map(|_| ()).map_err(broken)
    }

    fn save_account(&self) -> Result<()> {
        self.keep("account", &self.account.pickle())
    }

    /// All of it or none: a message and the state of the keys it was opened with go together.
    fn whole<T>(&mut self, f: impl FnOnce(&mut Vault) -> Result<T>) -> Result<T> {
        self.db.execute_batch("BEGIN IMMEDIATE").map_err(broken)?;
        match f(self) {
            Ok(v) => self.db.execute_batch("COMMIT").map_err(broken).map(|()| v),
            Err(e) => {
                let _ = self.db.execute_batch("ROLLBACK");
                // What the account did in memory didn't happen either.
                if let Ok(Some(pickle)) = self.kept::<AccountPickle>("account") {
                    self.account = Account::from_pickle(pickle);
                }
                Err(e)
            }
        }
    }

    // -- this PC's keys ---------------------------------------------------------------------------

    pub fn ed(&self) -> String {
        self.account.ed25519_key().to_base64()
    }

    fn one_time(&self, id: &str, key: &str) -> Value {
        json!({"id": id, "key": key, "sig": self.account.sign(keys::one_time(&self.ed(), id, key)).to_base64()})
    }

    /// The public half of this PC's keys, for the server, which has `left` of those to use once.
    pub fn public(&mut self, left: usize) -> Result<Value> {
        self.whole(|v| {
            const WANTED: usize = 50;
            let old: Option<(i64, Value)> = v.kept("fallback")?;
            // A new one each week. The one before still opens what was begun with it meanwhile.
            let fallback = match old {
                Some((at, key)) if now() - at < 7 * 24 * 3600 * 1000 => key,
                _ => {
                    v.account.generate_fallback_key();
                    let (id, key) = v.account.fallback_key().into_iter().next().ok_or_else(|| broken("no key was made"))?;
                    let key = v.one_time(&id.to_base64(), &key.to_base64());
                    v.keep("fallback", &(now(), &key))?;
                    key
                }
            };
            v.account.generate_one_time_keys(WANTED.saturating_sub(left));
            let once: Vec<Value> = v.account.one_time_keys().into_iter().map(|(id, key)| v.one_time(&id.to_base64(), &key.to_base64())).collect();
            // Should the server not get these, they are only never used.
            v.account.mark_keys_as_published();
            v.save_account()?;
            let (curve, ed) = (v.account.curve25519_key().to_base64(), v.ed());
            let sig = v.account.sign(keys::device(v.me, &curve, &ed)).to_base64();
            Ok(json!({"curve": curve, "ed": ed, "sig": sig, "fallback": fallback, "one_time": once}))
        })
    }

    // -- everyone's PCs ---------------------------------------------------------------------------

    pub fn pcs(&self, user: u64) -> Result<Vec<Pc>> {
        let mut q = self.db.prepare("SELECT id, ed, curve, trust, gone, says, at FROM pc WHERE user = ? ORDER BY id").map_err(broken)?;
        let rows = q.query_map([user as i64], |r| Ok(Pc {
            user, id: r.get::<_, i64>(0)? as u64, ed: r.get(1)?, curve: r.get(2)?, trust: Trust::parse(&r.get::<_, String>(3)?), gone: r.get(4)?,
            says: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(), at: r.get(6)?,
        })).map_err(broken)?;
        rows.collect::<std::result::Result<_, _>>().map_err(broken)
    }

    fn save_pc(&self, p: &Pc) -> Result<()> {
        self.db.execute("INSERT INTO pc (user, ed, curve, id, trust, gone, says, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT (user, ed) DO UPDATE SET id = ?4, trust = ?5, gone = ?6, says = ?7",
            params![p.user as i64, p.ed, p.curve, p.id as i64, p.trust.name(), p.gone, serde_json::to_string(&p.says).unwrap_or_default(), p.at])
            .map(|_| ()).map_err(broken)
    }

    /// Takes in the server's list of someone's PCs. True when anything is different now.
    pub fn sync(&mut self, user: u64, list: &Value) -> Result<bool> {
        let listed: Vec<Listed> = list.as_array().into_iter().flatten().filter_map(|v| serde_json::from_value(v.clone()).ok())
            .filter(|l: &Listed| keys::signed(&l.ed, &keys::device(user, &l.curve, &l.ed), &l.sig)).collect();
        let (me, mine) = (self.me, self.ed());
        self.whole(|v| {
            let before: BTreeMap<String, Pc> = v.pcs(user)?.into_iter().map(|p| (p.ed.clone(), p)).collect();
            let mut pcs: BTreeMap<String, Pc> = before.iter().map(|(k, p)| (k.clone(), Pc { gone: true, ..p.clone() })).collect();
            for l in listed {
                let says = l.approvals.iter().filter(|a| a.by != l.ed && keys::signed(&a.by, &keys::approval(user, &l.curve, &l.ed), &a.sig)).map(|a| a.by.clone()).collect();
                let trust = match before.get(&l.ed) {
                    Some(b) if b.curve != l.curve => continue,
                    // One that was gone and is back needs someone's word again.
                    Some(b) if !b.gone => b.trust,
                    _ if user == me && l.ed == mine => Trust::Verified,
                    _ => Trust::New,
                };
                let at = before.get(&l.ed).map_or_else(now, |b| b.at);
                pcs.insert(l.ed.clone(), Pc { user, id: l.id, ed: l.ed, curve: l.curve, trust, gone: false, says, at });
            }
            if user != me {
                if before.is_empty() && let Some(first) = pcs.values_mut().min_by_key(|p| p.id) {
                    first.trust = Trust::Known;
                }
                // Each one's word counts for the next.
                loop {
                    let good: BTreeMap<String, Trust> = pcs.values().filter(|p| !p.gone && p.trust.is_good()).map(|p| (p.ed.clone(), p.trust)).collect();
                    let next = pcs.values().find_map(|p| (!p.gone && !p.trust.is_good()).then(|| {
                        let by: Vec<Trust> = p.says.iter().filter_map(|s| good.get(s).copied()).collect();
                        (!by.is_empty()).then(|| (p.ed.clone(), if by.contains(&Trust::Verified) { Trust::Verified } else { Trust::Known }))
                    }).flatten());
                    let Some((ed, trust)) = next else { break };
                    if let Some(p) = pcs.get_mut(&ed) {
                        p.trust = trust;
                    }
                    if !before.is_empty() {
                        v.event(user, "pc_added")?;
                    }
                }
            }
            let mut changed = false;
            for (ed, p) in &pcs {
                if before.get(ed).is_none_or(|b| (b.id, b.trust, b.gone, &b.says) != (p.id, p.trust, p.gone, &p.says)) {
                    changed = true;
                    v.save_pc(p)?;
                }
            }
            Ok(changed)
        })
    }

    /// The PCs of someone that signed for one another, `ed` among them. Both have to have: one
    /// that got in by itself could sign for all the others.
    fn group(pcs: &[Pc], ed: &str) -> BTreeSet<String> {
        let mut group = BTreeSet::from([ed.to_string()]);
        while let Some(more) = pcs.iter().find(|p| !p.gone && !group.contains(&p.ed)
            && pcs.iter().any(|q| group.contains(&q.ed) && p.says.contains(&q.ed) && q.says.contains(&p.ed))) {
            group.insert(more.ed.clone());
        }
        group
    }

    /// The group that is compared for someone: that of a PC to decide on, or of the ones that
    /// are trusted already.
    fn compared(&self, user: u64, ed: Option<&str>) -> Result<BTreeSet<String>> {
        let pcs = self.pcs(user)?;
        let one = match ed {
            Some(ed) => pcs.iter().find(|p| !p.gone && p.ed == ed),
            None => pcs.iter().find(|p| !p.gone && p.trust.is_good()).or_else(|| pcs.iter().find(|p| !p.gone)),
        };
        Ok(Vault::group(&pcs, &one.ok_or_else(|| Error::new("private", "That PC is gone. Look again."))?.ed))
    }

    pub fn code(&self, user: u64, ed: Option<&str>) -> Result<Vec<String>> {
        let mine = Vault::group(&self.pcs(self.me)?, &self.ed());
        Ok(keys::code((self.me, &mine), (user, &self.compared(user, ed)?)))
    }

    /// The codes were the same. `code` is the one that was on screen: a PC that came since isn't in it.
    pub fn verified(&mut self, user: u64, ed: Option<&str>, code: &[String]) -> Result<()> {
        if self.code(user, ed)? != code {
            return Err(Error::new("private", "Their PCs changed since. Compare the new code."));
        }
        let group = self.compared(user, ed)?;
        self.whole(|v| {
            for p in v.pcs(user)?.iter().filter(|p| !p.gone && group.contains(&p.ed)) {
                v.save_pc(&Pc { trust: Trust::Verified, ..p.clone() })?;
            }
            v.db.execute("UPDATE person SET verified = ? WHERE user = ?", params![now(), user as i64]).map(|_| ()).map_err(broken)
        })
    }

    pub fn set_trust(&mut self, user: u64, ed: &str, trust: Trust) -> Result<()> {
        self.db.execute("UPDATE pc SET trust = ? WHERE user = ? AND ed = ?", params![trust.name(), user as i64, ed]).map(|_| ()).map_err(broken)
    }

    pub fn own_code(&self, ed: &str) -> Vec<String> {
        keys::own_code(self.me, &self.ed(), ed)
    }

    /// This PC's word for another of the same person's, once someone saw the same code on both:
    /// the server's number for that one, and the signature.
    pub fn word_for(&self, ed: &str) -> Result<(u64, String)> {
        let pc = self.pcs(self.me)?.into_iter().find(|p| !p.gone && p.ed == ed).ok_or_else(|| Error::new("private", "That PC is gone. Look again."))?;
        Ok((pc.id, self.account.sign(keys::approval(self.me, &pc.curve, &pc.ed)).to_base64()))
    }

    // -- sending ----------------------------------------------------------------------------------

    /// Where a message to someone goes: their PCs that are trusted, and one's own others.
    pub fn targets(&self, with: u64) -> Result<Vec<Pc>> {
        let mine = self.ed();
        Ok(self.pcs(with)?.into_iter().chain(self.pcs(self.me)?).filter(|p| !p.gone && p.trust.is_good() && p.ed != mine).collect())
    }

    pub fn has_session(&self, pc: &Pc) -> Result<bool> {
        self.db.query_row("SELECT EXISTS (SELECT 1 FROM session WHERE curve = ?)", [&pc.curve], |r| r.get(0)).map_err(broken)
    }

    /// Begins talking to a PC, with a key of its that the server gave.
    pub fn begin(&mut self, pc: &Pc, key: &Value) -> Result<()> {
        let bad = |_| Error::new("private", "The server gave a key that isn't that PC's.");
        let k: OneTime = serde_json::from_value(key.clone()).map_err(|_| bad(()))?;
        if !keys::signed(&pc.ed, &keys::one_time(&pc.ed, &k.id, &k.key), &k.sig) {
            return Err(bad(()));
        }
        let (curve, once) = (Curve25519PublicKey::from_base64(&pc.curve).map_err(|_| bad(()))?, Curve25519PublicKey::from_base64(&k.key).map_err(|_| bad(()))?);
        let session = self.account.create_outbound_session(SessionConfig::version_1(), curve, once).map_err(|_| bad(()))?;
        self.put_session(None, &pc.curve, &session)
    }

    fn put_session(&self, n: Option<i64>, curve: &str, session: &Session) -> Result<()> {
        let sealed = self.seal_json(&format!("session|{curve}"), &session.pickle())?;
        match n {
            Some(n) => self.db.execute("UPDATE session SET sealed = ? WHERE n = ?", params![sealed, n]),
            None => self.db.execute("INSERT INTO session (curve, used, sealed) VALUES (?, ?, ?)", params![curve, now(), sealed]),
        }.map_err(broken)?;
        self.db.execute("DELETE FROM session WHERE curve = ?1 AND n NOT IN (SELECT n FROM session WHERE curve = ?1 ORDER BY used DESC, n DESC LIMIT ?2)",
            params![curve, SESSIONS]).map(|_| ()).map_err(broken)
    }

    /// The last one something came over is first: the other end has that one too.
    fn sessions(&self, curve: &str) -> Result<Vec<(i64, Session)>> {
        let mut q = self.db.prepare("SELECT n, sealed FROM session WHERE curve = ? ORDER BY used DESC, n DESC").map_err(broken)?;
        let rows: Vec<(i64, Vec<u8>)> = q.query_map([curve], |r| Ok((r.get(0)?, r.get(1)?))).and_then(Iterator::collect).map_err(broken)?;
        rows.into_iter().map(|(n, s)| Ok((n, Session::from_pickle(self.unseal_json::<SessionPickle>(&format!("session|{curve}"), &s)?)))).collect()
    }

    /// A message for one PC, as the server is to pass it on. None before there is a session.
    #[allow(clippy::too_many_arguments)]
    fn lock(&mut self, pc: &Pc, with: u64, id: &str, at: i64, is: &str, text: &str, file: Option<&InFile>) -> Result<Option<Value>> {
        let Some((n, mut session)) = self.sessions(&pc.curve)?.into_iter().next() else { return Ok(None) };
        let mut inside = Inside { user: self.me, from: self.ed(), to: pc.ed.clone(), with, id: id.into(), at, is: is.into(), text: text.into(), file: file.cloned(), pad: String::new() };
        let long = serde_json::to_vec(&inside).map_err(broken)?.len();
        inside.pad = " ".repeat(long.next_multiple_of(STEP) - long);
        let (kind, body) = session.encrypt(serde_json::to_vec(&inside).map_err(broken)?).map_err(broken)?.to_parts();
        self.put_session(Some(n), &pc.curve, &session)?;
        Ok(Some(json!({"device": pc.id, "kind": kind, "body": B64.encode(body)})))
    }

    /// The copies of a message that is waiting to be sent, one for each PC there is a session with.
    pub fn copies(&mut self, id: &str, targets: &[Pc]) -> Result<Vec<Value>> {
        self.whole(|v| {
            let (with, at, sealed): (i64, i64, Vec<u8>) = v.db.query_row("SELECT user, at, sealed FROM message WHERE uid = ? AND pc = ''", [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(broken)?;
            let body: Value = v.unseal_json("message", &sealed)?;
            let file: Option<InFile> = serde_json::from_value(body["file"].clone()).ok();
            let text = file.as_ref().map_or_else(|| body["text"].as_str().unwrap_or_default().to_string(), |f| without_files(&f.name, f.size));
            let mut out = Vec::new();
            for pc in targets {
                if let Some(copy) = v.lock(pc, with as u64, id, at, "text", &text, file.as_ref())? {
                    v.db.execute("INSERT INTO copy VALUES (?1, ?2, ?3, 'waiting') ON CONFLICT (uid, pc) DO NOTHING", params![id, pc.id as i64, pc.user == v.me]).map_err(broken)?;
                    out.push(copy);
                }
            }
            Ok(out)
        })
    }

    /// Nothing to read: it has the other end take up the session it comes over.
    pub fn again(&mut self, pc: &Pc, id: &str) -> Result<Option<Value>> {
        self.whole(|v| v.lock(pc, pc.user, id, now(), "again", "", None))
    }

    // -- receiving ----------------------------------------------------------------------------------

    /// Opens one copy. The PC it is from has to be on the list already (`sync`).
    pub fn open_mail(&mut self, m: &Mail) -> Result<Got> {
        let mut pcs = self.pcs(m.user)?;
        // The server gives a number again once a PC is gone.
        pcs.sort_by_key(|p| (p.gone, std::cmp::Reverse(p.at)));
        let Some(pc) = pcs.into_iter().find(|p| p.id == m.device) else {
            if m.user == self.me || !is_uid(&m.id) || self.db.query_row("SELECT EXISTS (SELECT 1 FROM message WHERE uid = ? AND pc = 'unknown')", [&m.id], |r| r.get(0)).map_err(broken)? {
                return Ok(Got::Nothing);
            }
            // It was signed out for good since, and took its keys with it.
            self.whole(|v| v.put(m.user, &m.id, "unknown", false, now(), "", &json!({"is": "broken"})))?;
            return Ok(Got::Broken { user: m.user, pc: None });
        };
        let here: bool = self.db.query_row("SELECT EXISTS (SELECT 1 FROM seen WHERE pc = ? AND uid = ?)", [&pc.ed, &m.id], |r| r.get(0)).map_err(broken)?;
        if here || !is_uid(&m.id) || pc.ed == self.ed() {
            return Ok(Got::Nothing);
        }
        let opened = self.whole(|v| {
            let Some(plain) = v.unlock(&pc, m)? else { return Ok(None) };
            v.db.execute("INSERT INTO seen VALUES (?, ?)", [&pc.ed, &m.id]).map_err(broken)?;
            let Ok(inside) = serde_json::from_slice::<Inside>(&plain) else { return Ok(Some(Got::Nothing)) };
            // Written by whom the server says, and for this PC and no other.
            if inside.user != m.user || inside.from != pc.ed || inside.to != v.ed() || inside.id != m.id || inside.is != "text" {
                return Ok(Some(Got::Nothing));
            }
            let mine = m.user == v.me;
            // Only a PC someone let in may say what they wrote.
            if (mine && (!pc.trust.is_good() || inside.with == v.me)) || (!mine && inside.with != v.me) {
                return Ok(Some(Got::Nothing));
            }
            let body = match &inside.file {
                Some(f) if f.lock.is_good(f.size) => json!({"is": "text", "text": "", "file": InFile { name: files::shown(&f.name), ..f.clone() }}),
                _ => json!({"is": "text", "text": inside.text.chars().filter(|c| *c == '\n' || !c.is_control()).take(8000).collect::<String>()}),
            };
            let with = if mine { inside.with } else { m.user };
            let n = v.put(with, &m.id, &pc.ed, mine, inside.at.clamp(0, now()), if mine { "sent" } else { "" }, &body)?;
            if body["file"].is_object() {
                v.db.execute("INSERT INTO file (n, name, state) VALUES (?, ?, 'none')", params![n, new_name()]).map_err(broken)?;
            }
            Ok(Some(Got::Message { with, n, mine }))
        })?;
        if let Some(got) = opened {
            return Ok(got);
        }
        // Said once, however much comes over that session.
        let marked = self.whole(|v| {
            v.db.execute("INSERT INTO seen VALUES (?, ?)", [&pc.ed, &m.id]).map_err(broken)?;
            if m.user != v.me {
                v.put(m.user, &m.id, &pc.ed, false, now(), "", &json!({"is": "broken"}))?;
            }
            Ok(())
        });
        marked.map(|()| Got::Broken { user: m.user, pc: Some(pc) })
    }

    fn unlock(&mut self, pc: &Pc, m: &Mail) -> Result<Option<Vec<u8>>> {
        let Ok(body) = B64.decode(&m.body) else { return Ok(None) };
        let Ok(message) = OlmMessage::from_parts(m.kind as usize, &body) else { return Ok(None) };
        for (n, mut session) in self.sessions(&pc.curve)? {
            if let OlmMessage::PreKey(first) = &message && first.session_id() != session.session_id() {
                continue;
            }
            if let Ok(plain) = session.decrypt(&message) {
                self.put_session(Some(n), &pc.curve, &session)?;
                self.db.execute("UPDATE session SET used = ? WHERE n = ?", params![now(), n]).map_err(broken)?;
                return Ok(Some(plain));
            }
        }
        let OlmMessage::PreKey(first) = &message else { return Ok(None) };
        let Ok(curve) = Curve25519PublicKey::from_base64(&pc.curve) else { return Ok(None) };
        let Ok(begun) = self.account.create_inbound_session(SessionConfig::version_1(), curve, first) else { return Ok(None) };
        self.save_account()?;
        self.put_session(None, &pc.curve, &begun.session)?;
        Ok(Some(begun.plaintext))
    }

    // -- files --------------------------------------------------------------------------------------

    fn place(&self, name: &str) -> PathBuf {
        let mut place = self.beside.clone().into_os_string();
        place.push(format!("-{name}.file"));
        place.into()
    }

    /// A file that is going to be sent, before it is encrypted.
    pub fn write_file(&mut self, with: u64, name: &str, size: u64) -> Result<(String, i64)> {
        let id = format!("{:032x}", rand::random::<u128>());
        let n = self.whole(|v| {
            let n = v.put(with, &id, "", true, now(), "sending", &json!({"is": "text", "text": "", "file": {"name": files::shown(name), "size": size}}))?;
            v.db.execute("INSERT INTO file (n, name, state) VALUES (?, ?, 'new')", params![n, new_name()]).map_err(broken)?;
            Ok(n)
        })?;
        Ok((id, n))
    }

    pub fn file(&self, n: i64) -> Result<Option<Parcel>> {
        type Row = (String, i64, String, Vec<u8>, String, String, String);
        let row: Option<Row> = self.db.query_row("SELECT m.uid, m.user, m.pc, m.sealed, f.name, f.state, f.up FROM file f JOIN message m ON m.n = f.n WHERE f.n = ?", [n],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).optional().map_err(broken)?;
        let Some((uid, with, pc, sealed, name, is, up)) = row else { return Ok(None) };
        let about = self.unseal_json::<Value>("message", &sealed)?["file"].take();
        Ok(Some(Parcel {
            n, uid, with: with as u64, own: pc.is_empty(), is, place: self.place(&name), up, name: about["name"].as_str().unwrap_or("file").into(), size: about["size"].as_u64().unwrap_or(0),
            kind: about["kind"].as_str().map(String::from), lock: serde_json::from_value(about["lock"].clone()).ok(),
        }))
    }

    /// The file of one of this PC's own messages, if it is about one.
    pub fn file_of(&self, id: &str) -> Result<Option<i64>> {
        self.db.query_row("SELECT f.n FROM file f JOIN message m ON m.n = f.n WHERE m.uid = ? AND m.pc = ''", [id], |r| r.get(0)).optional().map_err(broken)
    }

    /// Keeps more about a file, in its message.
    fn add_to_file(&self, n: i64, what: &[(&str, Value)]) -> Result<()> {
        let sealed: Vec<u8> = self.db.query_row("SELECT sealed FROM message WHERE n = ?", [n], |r| r.get(0)).map_err(broken)?;
        let mut body: Value = self.unseal_json("message", &sealed)?;
        for (k, v) in what {
            body["file"][k] = v.clone();
        }
        self.db.execute("UPDATE message SET sealed = ? WHERE n = ?", params![self.seal_json("message", &body)?, n]).map(|_| ()).map_err(broken)
    }

    pub fn file_locked(&mut self, n: i64, lock: &Lock, kind: Option<&str>) -> Result<()> {
        self.whole(|v| {
            v.add_to_file(n, &[("lock", json!(lock)), ("kind", json!(kind))])?;
            v.file_is(n, "ready", None)
        })
    }

    pub fn file_is(&self, n: i64, state: &str, why: Option<&str>) -> Result<()> {
        self.db.execute("UPDATE file SET state = ?, why = ? WHERE n = ?", params![state, why, n]).map(|_| ()).map_err(broken)
    }

    /// What the server calls it, or nothing when it has to be sent there anew.
    pub fn file_up(&self, n: i64, up: &str) -> Result<()> {
        self.db.execute("UPDATE file SET up = ?, state = 'ready' WHERE n = ?", params![up, n]).map(|_| ()).map_err(broken)
    }

    /// All of it is on this PC, and the server needn't keep it.
    pub fn file_here(&mut self, n: i64, kind: Option<&str>) -> Result<()> {
        self.whole(|v| {
            v.add_to_file(n, &[("kind", json!(kind))])?;
            v.db.execute("INSERT OR IGNORE INTO let_go SELECT up FROM file WHERE n = ? AND up != ''", [n]).map_err(broken)?;
            v.file_is(n, "here", None)
        })
    }

    /// A message that names a file on the server was opened, now or before. What to download, if
    /// anything: it isn't by itself when a PC nobody vouched for sent it, or someone who is blocked.
    pub fn came(&mut self, m: &Mail, blocked: bool) -> Result<Option<i64>> {
        let Some(up) = m.file.as_deref().filter(|u| is_uid(u)) else { return Ok(None) };
        let pc = self.pcs(m.user)?.into_iter().filter(|p| p.id == m.device).min_by_key(|p| (p.gone, std::cmp::Reverse(p.at)));
        let found: Option<(i64, String)> = match &pc {
            Some(pc) => self.db.query_row("SELECT f.n, f.state FROM file f JOIN message m ON m.n = f.n WHERE m.uid = ? AND m.pc = ?", [&m.id, &pc.ed], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(broken)?,
            None => None,
        };
        match found {
            Some((n, state)) if state != "here" && state != "removed" => {
                // It may come a second time, sent again after it was gone. What is here of it is still good.
                let auto = m.user == self.me || (!blocked && pc.is_some_and(|p| p.trust.is_good()));
                self.db.execute("UPDATE file SET up = ?, state = ?, why = NULL WHERE n = ?", params![up, if auto { "wanted" } else { "ask" }, n]).map_err(broken)?;
                Ok(auto.then_some(n))
            }
            // Nobody here has any use for it.
            _ => self.db.execute("INSERT OR IGNORE INTO let_go VALUES (?)", [up]).map(|_| None).map_err(broken),
        }
    }

    /// What still has to be downloaded.
    pub fn wanted(&self) -> Result<Vec<i64>> {
        let mut q = self.db.prepare("SELECT n FROM file WHERE state = 'wanted' ORDER BY n").map_err(broken)?;
        q.query_map([], |r| r.get(0)).and_then(Iterator::collect).map_err(broken)
    }

    /// Files the server hasn't been told yet that this PC is done with.
    pub fn let_go(&self) -> Result<Vec<String>> {
        let mut q = self.db.prepare("SELECT up FROM let_go").map_err(broken)?;
        q.query_map([], |r| r.get(0)).and_then(Iterator::collect).map_err(broken)
    }

    pub fn told(&self, up: &str) -> Result<()> {
        self.db.execute("DELETE FROM let_go WHERE up = ?", [up]).map(|_| ()).map_err(broken)
    }

    /// The files of these messages are to go, on this PC and, where nobody else waits, on the server.
    fn drop_files(&self, which: &str, by: impl rusqlite::Params) -> Result<Vec<Dropped>> {
        let mut q = self.db.prepare(&format!("SELECT f.n, m.pc = '', f.up, f.name, f.state FROM file f JOIN message m ON m.n = f.n WHERE {which}")).map_err(broken)?;
        type Row = (i64, bool, String, String, String);
        let rows: Vec<Row> = q.query_map(by, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).and_then(Iterator::collect).map_err(broken)?;
        rows.into_iter().map(|(n, own, up, name, state)| {
            if !own && !up.is_empty() && ["ask", "wanted", "bad"].contains(&state.as_str()) {
                self.db.execute("INSERT OR IGNORE INTO let_go VALUES (?)", [&up]).map_err(broken)?;
            }
            Ok(Dropped { n, own, up, place: self.place(&name) })
        }).collect()
    }

    /// The file alone, and not that there was one.
    pub fn remove_file(&mut self, n: i64) -> Result<Vec<Dropped>> {
        self.whole(|v| {
            let gone = v.drop_files("f.n = ? AND m.state != 'sending'", [n])?;
            if !gone.is_empty() {
                v.file_is(n, "removed", None)?;
            }
            Ok(gone)
        })
    }

    /// One of this PC's own that is still on its way: it never was.
    pub fn take_back(&mut self, n: i64) -> Result<Vec<Dropped>> {
        self.whole(|v| {
            let gone = v.drop_files("f.n = ? AND m.pc = '' AND m.state = 'sending'", [n])?;
            if !gone.is_empty() {
                v.db.execute("DELETE FROM copy WHERE uid = (SELECT uid FROM message WHERE n = ?)", [n]).map_err(broken)?;
                v.db.execute("DELETE FROM file WHERE n = ?", [n]).map_err(broken)?;
                v.db.execute("DELETE FROM message WHERE n = ?", [n]).map_err(broken)?;
            }
            Ok(gone)
        })
    }

    /// Clears away files no message is about any more, as when the app ended at a bad moment.
    pub fn tidy(&self) -> Result<()> {
        let mut q = self.db.prepare("SELECT name FROM file WHERE state != 'removed'").map_err(broken)?;
        let known: BTreeSet<PathBuf> = q.query_map([], |r| r.get::<_, String>(0)).and_then(Iterator::collect::<std::result::Result<Vec<_>, _>>).map_err(broken)?
            .iter().flat_map(|n| [self.place(n), part_of(&self.place(n))]).collect();
        let (Some(folder), Some(begins)) = (self.beside.parent(), self.beside.file_name().map(|n| format!("{}-", n.to_string_lossy()))) else { return Ok(()) };
        for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let ours = f.path().extension().is_some_and(|e| e == "file" || e == "part");
            if ours && f.file_name().to_string_lossy().starts_with(&begins) && !known.contains(&f.path()) {
                let _ = std::fs::remove_file(f.path());
            }
        }
        Ok(())
    }

    // -- conversations ------------------------------------------------------------------------------

    /// `state` is what became of one's own message; those of others have none.
    #[allow(clippy::too_many_arguments)]
    fn put(&self, with: u64, uid: &str, pc: &str, mine: bool, at: i64, state: &str, body: &Value) -> Result<i64> {
        self.db.execute("INSERT OR IGNORE INTO person (user, sealed) VALUES (?, ?)", params![with as i64, self.seal_json("person", &json!({}))?]).map_err(broken)?;
        self.db.execute("INSERT INTO message (user, uid, pc, mine, at, state, sealed) VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![with as i64, uid, pc, mine, at, state, self.seal_json("message", body)?]).map_err(broken)?;
        Ok(self.db.last_insert_rowid())
    }

    /// Something that happened, between the messages.
    fn event(&self, with: u64, is: &str) -> Result<()> {
        // A conversation there is none of isn't begun by it.
        let there: bool = self.db.query_row("SELECT EXISTS (SELECT 1 FROM message WHERE user = ?)", [with as i64], |r| r.get(0)).map_err(broken)?;
        if there {
            self.put(with, &format!("{:032x}", rand::random::<u128>()), "event", true, now(), "", &json!({"is": is}))?;
        }
        Ok(())
    }

    /// A message of this PC's own, before it is sent anywhere.
    pub fn write(&mut self, with: u64, text: &str) -> Result<String> {
        let id = format!("{:032x}", rand::random::<u128>());
        self.whole(|v| v.put(with, &id, "", true, now(), "sending", &json!({"is": "text", "text": text})))?;
        Ok(id)
    }

    pub fn set_state(&mut self, id: &str, state: &str, why: Option<&str>) -> Result<()> {
        self.whole(|v| {
            let found: Option<(i64, Vec<u8>)> = v.db.query_row("SELECT n, sealed FROM message WHERE uid = ? AND pc = ''", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(broken)?;
            let Some((n, sealed)) = found else { return Ok(()) };
            let mut body: Value = v.unseal_json("message", &sealed)?;
            body["why"] = why.into();
            if state == "sending" {
                v.db.execute("DELETE FROM copy WHERE uid = ?", [id]).map_err(broken)?;
            }
            // News of its arrival can come before that it was sent.
            v.db.execute("UPDATE message SET state = ?1, sealed = ?2 WHERE n = ?3 AND (?1 != 'sent' OR state = 'sending')", params![state, v.seal_json("message", &body)?, n]).map(|_| ()).map_err(broken)
        })
    }

    /// The conversation a message of this PC's is in, while it still has to be sent.
    pub fn unsent(&self, id: &str) -> Result<Option<u64>> {
        self.db.query_row("SELECT user FROM message WHERE uid = ? AND pc = '' AND state = 'sending'", [id], |r| r.get::<_, i64>(0)).optional().map(|u| u.map(|u| u as u64)).map_err(broken)
    }

    pub fn outbox(&self) -> Result<Vec<String>> {
        let mut q = self.db.prepare("SELECT uid FROM message WHERE state = 'sending' ORDER BY n").map_err(broken)?;
        q.query_map([], |r| r.get(0)).and_then(Iterator::collect).map_err(broken)
    }

    /// One PC has a copy, or nobody picked it up. The conversation it is in, if that shows.
    pub fn receipt(&mut self, id: &str, pc: u64, taken: bool) -> Result<()> {
        self.whole(|v| {
            v.db.execute("UPDATE copy SET state = ? WHERE uid = ? AND pc = ?", params![if taken { "taken" } else { "expired" }, id, pc as i64]).map_err(broken)?;
            let (taken, waiting, all): (i64, i64, i64) = v.db.query_row(
                "SELECT COALESCE(SUM(state = 'taken'), 0), COALESCE(SUM(state = 'waiting'), 0), COUNT(*) FROM copy WHERE uid = ? AND own = 0", [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(broken)?;
            let state = if taken > 0 { "delivered" } else if all > 0 && waiting == 0 { "expired" } else { return Ok(()) };
            v.db.execute("UPDATE message SET state = ? WHERE uid = ? AND pc = ''", [state, id]).map(|_| ()).map_err(broken)
        })
    }

    /// How many messages to someone wait on the server.
    pub fn waiting(&self, with: u64) -> Result<i64> {
        self.db.query_row("SELECT COUNT(DISTINCT c.uid) FROM copy c JOIN message m ON m.uid = c.uid AND m.pc = '' WHERE m.user = ? AND c.own = 0 AND c.state = 'waiting' AND m.state IN ('sent', 'delivered')",
            [with as i64], |r| r.get(0)).map_err(broken)
    }

    /// The messages before `before`, the newest last, and whether there are more.
    pub fn messages(&self, with: u64, before: Option<i64>) -> Result<Value> {
        let mut q = self.db.prepare("SELECT n, uid, pc, mine, at, state, sealed FROM message WHERE user = ? AND n < ? ORDER BY n DESC LIMIT ?").map_err(broken)?;
        type Row = (i64, String, String, bool, i64, String, Vec<u8>);
        let mut rows: Vec<Row> = q.query_map(params![with as i64, before.unwrap_or(i64::MAX), PAGE + 1],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).and_then(Iterator::collect).map_err(broken)?;
        let more = rows.len() as i64 > PAGE;
        rows.truncate(PAGE as usize);
        let trust: BTreeMap<String, Trust> = self.pcs(with)?.into_iter().map(|p| (p.ed, p.trust)).collect();
        let messages = rows.into_iter().rev().map(|(n, uid, pc, mine, at, state, sealed)| {
            let mut m: Value = self.unseal_json("message", &sealed)?;
            if m["file"].is_object() {
                let (is, why): (String, Option<String>) = self.db.query_row("SELECT state, why FROM file WHERE n = ?", [n], |r| Ok((r.get(0)?, r.get(1)?))).map_err(broken)?;
                // Its key stays here.
                m["file"] = json!({"name": m["file"]["name"], "size": m["file"]["size"], "kind": m["file"]["kind"], "is": is, "why": why});
            }
            for (k, v) in [("n", json!(n)), ("id", json!(uid)), ("mine", json!(mine)), ("here", json!(pc.is_empty())), ("at", json!(at)), ("state", json!(state)),
                           // Written on a PC that nobody vouched for.
                           ("doubt", json!(!mine && trust.get(&pc).is_some_and(|t| !t.is_good())))] {
                m[k] = v;
            }
            Ok(m)
        }).collect::<Result<Vec<Value>>>()?;
        Ok(json!({"messages": messages, "more": more}))
    }

    pub fn text(&self, n: i64) -> Result<String> {
        let sealed: Vec<u8> = self.db.query_row("SELECT sealed FROM message WHERE n = ?", [n], |r| r.get(0)).map_err(broken)?;
        let body: Value = self.unseal_json("message", &sealed)?;
        Ok(match body["file"]["name"].as_str() {
            Some(name) => format!("Sent a file: {name}"),
            None => body["text"].as_str().unwrap_or_default().into(),
        })
    }

    /// Everyone there is a conversation with, the latest first.
    pub fn people(&self) -> Result<Vec<Value>> {
        let mut q = self.db.prepare("SELECT p.user, p.sealed, p.muted, p.verified, MAX(m.n), MAX(m.at),
            (SELECT COUNT(*) FROM message u WHERE u.user = p.user AND u.mine = 0 AND u.n > p.read)
            FROM person p JOIN message m ON m.user = p.user GROUP BY p.user ORDER BY MAX(m.n) DESC").map_err(broken)?;
        type Row = (i64, Vec<u8>, bool, Option<i64>, i64, i64, i64);
        let rows: Vec<Row> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).and_then(Iterator::collect).map_err(broken)?;
        rows.into_iter().map(|(user, sealed, muted, verified, n, at, unread)| {
            let about: Value = self.unseal_json("person", &sealed)?;
            Ok(json!({"user": user, "name": about["name"], "username": about["username"], "avatar_url": about["avatar_url"],
                      "muted": muted, "verified_at": verified, "n": n, "at": at, "unread": unread, "trust": self.trust(user as u64)?}))
        }).collect()
    }

    /// How sure it is who someone is: "verified", "known", "new" with a PC to decide on, or
    /// "none" before there is any.
    pub fn trust(&self, user: u64) -> Result<&'static str> {
        let pcs: Vec<Pc> = self.pcs(user)?.into_iter().filter(|p| !p.gone).collect();
        Ok(if pcs.is_empty() { "none" }
           else if pcs.iter().any(|p| p.trust == Trust::New) { "new" }
           else if pcs.iter().filter(|p| p.trust.is_good()).all(|p| p.trust == Trust::Verified) && pcs.iter().any(|p| p.trust.is_good()) { "verified" }
           else { "known" })
    }

    /// Keeps up with what people call themselves. True when a conversation shows something else now.
    pub fn named(&mut self, people: &[Value]) -> Result<bool> {
        let mut changed = false;
        for p in people {
            let Some(id) = p["id"].as_u64() else { continue };
            let sealed: Option<Vec<u8>> = self.db.query_row("SELECT sealed FROM person WHERE user = ?", [id as i64], |r| r.get(0)).optional().map_err(broken)?;
            let Some(sealed) = sealed else { continue };
            let new = json!({"name": p["name"], "username": p["username"], "avatar_url": p["avatar_url"]});
            if self.unseal_json::<Value>("person", &sealed)? != new {
                self.db.execute("UPDATE person SET sealed = ? WHERE user = ?", params![self.seal_json("person", &new)?, id as i64]).map_err(broken)?;
                changed = true;
            }
        }
        Ok(changed)
    }

    pub fn read(&mut self, with: u64) -> Result<bool> {
        self.db.execute("UPDATE person SET read = (SELECT COALESCE(MAX(n), 0) FROM message WHERE user = ?1)
                         WHERE user = ?1 AND EXISTS (SELECT 1 FROM message WHERE user = ?1 AND mine = 0 AND n > person.read)", [with as i64])
            .map(|n| n > 0).map_err(broken)
    }

    pub fn mute(&mut self, with: u64, on: bool) -> Result<()> {
        self.db.execute("UPDATE person SET muted = ? WHERE user = ?", params![on, with as i64]).map(|_| ()).map_err(broken)
    }

    pub fn muted(&self, with: u64) -> Result<bool> {
        self.db.query_row("SELECT muted FROM person WHERE user = ?", [with as i64], |r| r.get(0)).optional().map(|m| m.unwrap_or(false)).map_err(broken)
    }

    /// The conversation goes from this PC. Whose PCs are trusted stays: a stranger's isn't taken
    /// for the first one because of it.
    pub fn delete(&mut self, with: u64) -> Result<Vec<Dropped>> {
        self.whole(|v| {
            let gone = v.drop_files("m.user = ?", [with as i64])?;
            v.db.execute("DELETE FROM file WHERE n IN (SELECT n FROM message WHERE user = ?)", [with as i64]).map_err(broken)?;
            v.db.execute("DELETE FROM copy WHERE uid IN (SELECT uid FROM message WHERE user = ? AND pc = '')", [with as i64]).map_err(broken)?;
            v.db.execute("DELETE FROM message WHERE user = ?", [with as i64]).map_err(broken)?;
            Ok(gone)
        })
    }

    pub fn delete_one(&mut self, id: &str) -> Result<Vec<Dropped>> {
        const ONE: &str = "m.uid = ? AND m.pc = '' AND m.state IN ('failed', 'expired')";
        self.whole(|v| {
            let gone = v.drop_files(ONE, [id])?;
            v.db.execute(&format!("DELETE FROM file WHERE n IN (SELECT n FROM message m WHERE {ONE})"), [id]).map_err(broken)?;
            v.db.execute(&format!("DELETE FROM message AS m WHERE {ONE}"), [id]).map_err(broken)?;
            Ok(gone)
        })
    }
}

/// What a file is called on this PC, which says nothing of it.
fn new_name() -> String {
    format!("{:032x}", rand::random::<u128>())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(std::path::PathBuf);
    impl Home {
        fn new() -> Home {
            Home(std::env::temp_dir().join(format!("hearth-vault-{:x}", rand::random::<u64>())))
        }
        fn vault(&self, name: &str, me: u64) -> Vault {
            Vault::open(&self.0.join(name), &[7; 32], me).unwrap()
        }
    }
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// What the server does: lists of PCs, keys to use once, and passing on.
    #[derive(Default)]
    struct Server { pcs: BTreeMap<u64, Vec<Value>>, keys: BTreeMap<u64, Vec<Value>> }
    impl Server {
        fn register(&mut self, id: u64, v: &mut Vault) {
            let mut p = v.public(0).unwrap();
            self.keys.insert(id, p["one_time"].as_array().unwrap().clone());
            p["id"] = id.into();
            p["approvals"] = json!([]);
            self.pcs.entry(v.me).or_default().push(p);
        }
        fn list(&self, user: u64) -> Value {
            json!(self.pcs.get(&user).cloned().unwrap_or_default())
        }
        fn approve(&mut self, by: &Vault, ed: &str) {
            let (id, sig) = by.word_for(ed).unwrap();
            let pc = self.pcs.get_mut(&by.me).unwrap().iter_mut().find(|p| p["id"] == id).unwrap();
            pc["approvals"].as_array_mut().unwrap().push(json!({"by": by.ed(), "sig": sig}));
        }
        fn sync(&self, v: &mut Vault) {
            for user in self.pcs.keys() {
                v.sync(*user, &self.list(*user)).unwrap();
            }
        }
        /// Sends, and gives the mail each PC gets by its number.
        fn send(&mut self, v: &mut Vault, from: u64, with: u64, text: &str) -> BTreeMap<u64, Mail> {
            let id = v.write(with, text).unwrap();
            let targets = v.targets(with).unwrap();
            for t in &targets {
                if !v.has_session(t).unwrap() {
                    v.begin(t, &self.keys.get_mut(&t.id).unwrap().remove(0)).unwrap();
                }
            }
            v.copies(&id, &targets).unwrap().into_iter().enumerate().map(|(n, c)| (c["device"].as_u64().unwrap(), Mail {
                n: n as u64, id: id.clone(), user: v.me, device: from, kind: c["kind"].as_u64().unwrap(), body: c["body"].as_str().unwrap().into(), file: None,
            })).collect()
        }
    }

    fn texts(v: &Vault, with: u64) -> Vec<String> {
        v.messages(with, None).unwrap()["messages"].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap_or(m["is"].as_str().unwrap()).to_string()).collect()
    }

    fn got(v: &mut Vault, m: &Mail) -> &'static str {
        match v.open_mail(m).unwrap() { Got::Message { mine: true, .. } => "mine", Got::Message { .. } => "message", Got::Nothing => "nothing", Got::Broken { .. } => "broken" }
    }

    #[test]
    fn a_conversation() {
        let (home, mut server) = (Home::new(), Server::default());
        let (mut sam, mut ana) = (home.vault("sam", 1), home.vault("ana", 2));
        server.register(10, &mut sam);
        server.register(20, &mut ana);
        server.sync(&mut sam);
        server.sync(&mut ana);
        let first = server.send(&mut sam, 10, 2, "hi, a secret").remove(&20).unwrap();
        assert!(!B64.decode(&first.body).unwrap().windows(6).any(|w| w == b"secret"));
        assert_eq!((got(&mut ana, &first), got(&mut ana, &first)), ("message", "nothing"));
        // Both ways, out of order, and after a restart.
        let back = server.send(&mut ana, 20, 1, "hello").remove(&10).unwrap();
        assert_eq!(got(&mut sam, &back), "message");
        let (a, b) = (server.send(&mut sam, 10, 2, "one"), server.send(&mut sam, 10, 2, "two"));
        assert_eq!(got(&mut ana, &b[&20]), "message");
        drop(ana);
        let mut ana = home.vault("ana", 2);
        assert_eq!(got(&mut ana, &a[&20]), "message");
        assert_eq!(texts(&ana, 1), ["hi, a secret", "hello", "two", "one"]);
        assert_eq!(ana.people().unwrap()[0]["unread"], 3);
        assert!(ana.read(1).unwrap() && !ana.read(1).unwrap());
        assert_eq!(ana.people().unwrap()[0]["unread"], 0);
        // Nothing of it is readable in the file.
        for f in std::fs::read_dir(&home.0).unwrap().flatten() {
            let all = std::fs::read(f.path()).unwrap();
            assert!(!all.windows(6).any(|w| w == b"secret"), "{:?}", f.path());
        }
        assert!(Vault::open(&home.0.join("ana"), &[8; 32], 2).is_err());
        ana.delete(1).unwrap();
        assert!(ana.people().unwrap().is_empty());
        assert_eq!(got(&mut ana, &first), "nothing");
    }

    #[test]
    fn what_was_changed_on_the_way_isnt_shown() {
        let (home, mut server) = (Home::new(), Server::default());
        let (mut sam, mut ana, mut eve) = (home.vault("sam", 1), home.vault("ana", 2), home.vault("eve", 3));
        for (id, v) in [(10, &mut sam), (20, &mut ana), (30, &mut eve)] {
            server.register(id, v);
        }
        for v in [&mut sam, &mut ana, &mut eve] {
            server.sync(v);
        }
        let m = server.send(&mut sam, 10, 2, "for you").remove(&20).unwrap();
        // Said to be Eve's.
        assert_eq!(got(&mut ana, &Mail { user: 3, device: 30, ..m.clone() }), "broken");
        let mut bytes = B64.decode(&m.body).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        assert_eq!(got(&mut ana, &Mail { body: B64.encode(bytes), ..m.clone() }), "broken");
        // Under another number the same message isn't another one.
        let n = server.send(&mut sam, 10, 2, "again").remove(&20).unwrap();
        assert_eq!(got(&mut ana, &Mail { id: "0".repeat(32), ..n }), "nothing");
        // One from a PC that isn't listed shows that there was something, once.
        let stray = Mail { device: 99, id: "a".repeat(32), ..m.clone() };
        assert_eq!((got(&mut ana, &stray), got(&mut ana, &stray)), ("broken", "nothing"));
        // And a message still gets through after all that.
        let n = server.send(&mut sam, 10, 2, "still here").remove(&20).unwrap();
        assert_eq!(got(&mut ana, &n), "message");
        // Eve can't have her PC taken for Sam's, nor give out another's keys as hers.
        assert!(!ana.sync(1, &json!([server.pcs[&1][0], server.pcs[&3][0]])).unwrap());
        let sams = ana.pcs(1).unwrap().remove(0);
        assert!(ana.begin(&sams, &server.keys[&30][0].clone()).is_err());
    }

    #[test]
    fn a_new_pc_needs_anothers_word() {
        let (home, mut server) = (Home::new(), Server::default());
        let (mut sam, mut ana) = (home.vault("sam", 1), home.vault("ana", 2));
        server.register(10, &mut sam);
        server.register(20, &mut ana);
        server.sync(&mut sam);
        server.sync(&mut ana);
        let m = server.send(&mut sam, 10, 2, "hi").remove(&20).unwrap();
        got(&mut ana, &m);
        assert_eq!(ana.trust(1).unwrap(), "known");
        // Sam signs in on a laptop.
        let mut laptop = home.vault("laptop", 1);
        server.register(11, &mut laptop);
        for v in [&mut sam, &mut ana, &mut laptop] {
            server.sync(v);
        }
        assert_eq!((ana.trust(1).unwrap(), ana.targets(1).unwrap().len()), ("new", 1));
        assert!(server.send(&mut sam, 10, 2, "only you").keys().eq([&20]));
        // What it writes is shown with a warning, and its word for itself is worth nothing.
        let m = server.send(&mut laptop, 11, 2, "it's me").remove(&20).unwrap();
        got(&mut ana, &m);
        assert_eq!(ana.messages(1, None).unwrap()["messages"][1]["doubt"], true);
        server.approve(&laptop, &sam.ed());
        server.sync(&mut ana);
        assert_eq!(ana.trust(1).unwrap(), "new");
        // Both see the same code, and say so.
        assert_eq!(sam.own_code(&laptop.ed()), laptop.own_code(&sam.ed()));
        server.approve(&sam, &laptop.ed());
        sam.set_trust(1, &laptop.ed(), Trust::Verified).unwrap();
        laptop.set_trust(1, &sam.ed(), Trust::Verified).unwrap();
        for v in [&mut sam, &mut ana, &mut laptop] {
            server.sync(v);
        }
        assert_eq!((ana.trust(1).unwrap(), ana.targets(1).unwrap().len()), ("known", 2));
        assert_eq!(texts(&ana, 1).last().unwrap(), "pc_added");
        let sent = server.send(&mut sam, 10, 2, "everywhere");
        assert!(sent.keys().eq([&11, &20]));
        assert_eq!((got(&mut laptop, &sent[&11]), got(&mut ana, &sent[&20])), ("mine", "message"));
        // The codes agree on both ends, on either PC, and hold for both.
        let code = ana.code(1, None).unwrap();
        assert_eq!((&code, &code), (&sam.code(2, None).unwrap(), &laptop.code(2, None).unwrap()));
        ana.verified(1, None, &code).unwrap();
        assert_eq!(ana.trust(1).unwrap(), "verified");
        // One that comes back after it was taken off is new again, as is a stranger's.
        let all = server.list(1);
        ana.sync(1, &json!([all[0]])).unwrap();
        assert_eq!((ana.targets(1).unwrap().len(), ana.trust(1).unwrap()), (1, "verified"));
        let mut alone = all[1].clone();
        alone["approvals"] = json!([]);
        ana.sync(1, &json!([all[0], alone])).unwrap();
        assert_eq!(ana.trust(1).unwrap(), "new");
        assert!(ana.verified(1, None, &code).is_err());
        ana.set_trust(1, &laptop.ed(), Trust::LeftOut).unwrap();
        assert_eq!((ana.targets(1).unwrap().len(), ana.trust(1).unwrap()), (1, "verified"));
    }

    #[test]
    fn a_file() {
        let (home, mut server) = (Home::new(), Server::default());
        let (mut sam, mut ana) = (home.vault("sam.db", 1), home.vault("ana.db", 2));
        server.register(10, &mut sam);
        server.register(20, &mut ana);
        server.sync(&mut sam);
        server.sync(&mut ana);
        let send = |server: &mut Server, sam: &mut Vault, id: &str| {
            let targets = sam.targets(2).unwrap();
            if !sam.has_session(&targets[0]).unwrap() {
                sam.begin(&targets[0], &server.keys.get_mut(&20).unwrap().remove(0)).unwrap();
            }
            let copy = sam.copies(id, &targets).unwrap().remove(0);
            Mail { n: 1, id: id.into(), user: 1, device: 10, kind: copy["kind"].as_u64().unwrap(), body: copy["body"].as_str().unwrap().into(), file: Some("a".repeat(32)) }
        };
        let plain = home.0.join("holiday.mp4");
        std::fs::write(&plain, [9; 5000]).unwrap();
        let (id, n) = sam.write_file(2, "holi\u{202e}day.mp4", 5000).unwrap();
        let p = sam.file(n).unwrap().unwrap();
        assert_eq!((p.is.as_str(), p.own, p.name.as_str(), p.size, p.lock.is_none(), sam.file_of(&id).unwrap()), ("new", true, "holiday.mp4", 5000, true, Some(n)));
        let lock = files::lock(&plain, 5000, 1 << 20, &p.place, &Default::default()).unwrap();
        sam.file_locked(n, &lock, Some("video/mp4")).unwrap();
        sam.file_up(n, &"a".repeat(32)).unwrap();

        // It arrives with its key, which no list of messages has in it.
        let mail = send(&mut server, &mut sam, &id);
        assert_eq!((got(&mut ana, &mail), ana.came(&mail, false).unwrap()), ("message", Some(1)));
        let all = ana.messages(1, None).unwrap();
        assert_eq!(all["messages"][0]["file"], json!({"name": "holiday.mp4", "size": 5000, "kind": null, "is": "wanted", "why": null}));
        assert!(!all.to_string().contains(&serde_json::to_value(&lock).unwrap()["key"].as_str().unwrap().to_string()));
        let q = ana.file(1).unwrap().unwrap();
        assert_eq!((ana.wanted().unwrap(), q.own, q.lock == Some(lock.clone()), ana.text(1).unwrap().as_str()), (vec![1], false, true, "Sent a file: holiday.mp4"));
        std::fs::copy(&p.place, &q.place).unwrap();
        ana.file_here(1, Some("video/mp4")).unwrap();
        assert_eq!((ana.wanted().unwrap(), ana.let_go().unwrap()), (vec![], vec!["a".repeat(32)]));
        ana.told(&"a".repeat(32)).unwrap();
        // Come again, it isn't downloaded again, but the server hears that it can go.
        let again = Mail { file: Some("b".repeat(32)), ..mail.clone() };
        assert_eq!((got(&mut ana, &again), ana.came(&again, false).unwrap(), ana.let_go().unwrap()), ("nothing", None, vec!["b".repeat(32)]));
        ana.told(&"b".repeat(32)).unwrap();

        // From someone who is blocked it waits for a click. A made up name leads nowhere.
        let (id, _) = sam.write_file(2, "x", 5000).unwrap();
        let n = sam.file_of(&id).unwrap().unwrap();
        sam.file_locked(n, &lock, None).unwrap();
        let mail = send(&mut server, &mut sam, &id);
        assert_eq!(got(&mut ana, &mail), "message");
        assert_eq!(ana.came(&Mail { file: Some("../device".into()), ..mail.clone() }, false).unwrap(), None);
        assert_eq!(ana.messages(1, None).unwrap()["messages"][1]["file"]["is"], "none");
        assert_eq!(ana.came(&mail, true).unwrap(), None);
        assert_eq!(ana.messages(1, None).unwrap()["messages"][1]["file"]["is"], "ask");
        assert!(ana.let_go().unwrap().is_empty());

        // What nobody knows is cleared away, and with the conversation goes all of it.
        let stray = home.0.join("ana-0.file");
        std::fs::write(&stray, "").unwrap();
        ana.tidy().unwrap();
        assert!(!stray.exists() && q.place.exists() && p.place.exists());
        let gone = ana.delete(1).unwrap();
        gone.iter().for_each(Dropped::clear);
        assert_eq!((gone.len(), q.place.exists(), ana.let_go().unwrap()), (2, false, vec!["a".repeat(32)]));
        // One that is on its way can be taken back, and then never was.
        assert_eq!(sam.take_back(n).unwrap().len(), 1);
        assert!(sam.file(n).unwrap().is_none() && sam.outbox().unwrap().len() == 1);
    }

    #[test]
    fn an_app_that_knows_no_files() {
        #[derive(Deserialize)]
        struct Old { is: String, text: String }
        let new = Inside { user: 1, from: "a".into(), to: "b".into(), with: 2, id: "c".into(), at: 1, is: "text".into(), text: without_files("a.mp4", 12_600_000), pad: String::new(),
                           file: Some(InFile { name: "a.mp4".into(), size: 1, lock: serde_json::from_value(json!({"key": "", "nonce": "", "hash": "", "sealed": 1})).unwrap() }) };
        let old: Old = serde_json::from_slice(&serde_json::to_vec(&new).unwrap()).unwrap();
        assert_eq!((old.is.as_str(), old.text.as_str()), ("text", "Sent a file: a.mp4 (12 MB). Update Hearth to get files."));
        // And what an app from then writes is read here.
        let text = serde_json::to_string(&Inside { file: None, ..new }).unwrap();
        assert!(!text.contains("file\":"));
        assert!(serde_json::from_str::<Inside>(&text).unwrap().file.is_none());
    }

    #[test]
    fn what_became_of_a_message() {
        let (home, mut server) = (Home::new(), Server::default());
        let (mut sam, mut ana) = (home.vault("sam", 1), home.vault("ana", 2));
        server.register(10, &mut sam);
        server.register(20, &mut ana);
        server.sync(&mut sam);
        let id = server.send(&mut sam, 10, 2, "hi")[&20].id.clone();
        let state = |v: &Vault| v.messages(2, None).unwrap()["messages"][0]["state"].as_str().unwrap().to_string();
        assert_eq!((state(&sam), sam.outbox().unwrap(), sam.unsent(&id).unwrap()), ("sending".into(), vec![id.clone()], Some(2)));
        sam.set_state(&id, "sent", None).unwrap();
        assert_eq!((state(&sam).as_str(), sam.waiting(2).unwrap()), ("sent", 1));
        sam.receipt(&id, 20, false).unwrap();
        assert_eq!((state(&sam).as_str(), sam.waiting(2).unwrap()), ("expired", 0));
        sam.set_state(&id, "sending", None).unwrap();
        sam.copies(&id, &sam.targets(2).unwrap()).unwrap();
        // It got there before the server's word that it was sent.
        sam.receipt(&id, 20, true).unwrap();
        sam.set_state(&id, "sent", None).unwrap();
        assert_eq!(state(&sam), "delivered");
        assert!(sam.named(&[json!({"id": 2, "name": "Ana"})]).unwrap() && !sam.named(&[json!({"id": 2, "name": "Ana"})]).unwrap());
    }
}
