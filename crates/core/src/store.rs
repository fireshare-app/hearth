//! The servers someone has added, and their device tokens. The list is a file; the tokens are
//! in the system's credential store (Windows Credential Manager), never in the file.
use crate::address::Address;
use crate::{Error, Result, disk};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    /// This app's own name for it: what the interface says instead of an address.
    pub id: String,
    pub address: Address,
    pub name: String,
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// An account was asked for there, and its administrator hasn't answered.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waiting: bool,
}

pub trait Secrets: Send + Sync {
    /// None when there is none. That it couldn't be looked up is an error, and not the same:
    /// taken for it, a key that is there would be written over.
    fn get(&self, id: &str) -> Result<Option<String>>;
    fn set(&self, id: &str, token: &str) -> Result<()>;
    fn remove(&self, id: &str);
}

const KEEPER: &str = if cfg!(target_os = "macos") { "The keychain" } else { "Windows" };

/// Windows Credential Manager, or the Mac's keychain.
pub struct SystemSecrets;

impl SystemSecrets {
    fn entry(id: &str) -> keyring::Result<keyring::Entry> {
        // The app's first name. Under another, everyone would be signed out.
        keyring::Entry::new("Fireshare", id)
    }
}

impl Secrets for SystemSecrets {
    fn get(&self, id: &str) -> Result<Option<String>> {
        match SystemSecrets::entry(id).and_then(|e| e.get_password()) {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(Error::new("store", format!("{KEEPER} didn't let Hearth read what it keeps there. Try again, or restart the app."))),
        }
    }
    fn set(&self, id: &str, token: &str) -> Result<()> {
        SystemSecrets::entry(id).and_then(|e| e.set_password(token)).map_err(|_| Error::new("store", format!("{KEEPER} would not save the sign-in. Try again.")))
    }
    fn remove(&self, id: &str) {
        if let Ok(e) = SystemSecrets::entry(id) {
            let _ = e.delete_credential();
        }
    }
}

pub struct Servers {
    file: PathBuf,
    list: Mutex<Vec<Server>>,
    secrets: Box<dyn Secrets>,
}

impl Servers {
    pub fn open(file: &Path, secrets: Box<dyn Secrets>) -> Servers {
        // One that can't be read, nor its copy, starts empty; what it held is signed in to again.
        let list = disk::read(file).unwrap_or_default();
        Servers { file: file.into(), list: Mutex::new(list), secrets }
    }

    pub fn list(&self) -> Vec<Server> {
        self.list.lock().unwrap().clone()
    }

    pub fn get(&self, id: &str) -> Result<Server> {
        self.list().into_iter().find(|s| s.id == id).ok_or_else(|| Error::new("no_server", "That server isn't in the app any more."))
    }

    pub fn token(&self, id: &str) -> Result<String> {
        self.secrets.get(id)?.ok_or_else(signed_out)
    }

    /// Keep a sign-in. Signing in again to a server that is here takes the old one's place.
    pub fn add(&self, address: Address, name: &str, username: &str, token: &str) -> Result<Server> {
        let server = self.put(address, name, username, token, false)?;
        self.secrets.remove(&claim_of(&server.id));
        Ok(server)
    }

    /// Keep what signs in to an account once it is approved.
    pub fn wait(&self, address: Address, name: &str, username: &str, claim: &str) -> Result<Server> {
        if self.list().iter().any(|s| s.address == address && self.token(&s.id).is_ok()) {
            return Err(Error::new("conflict", "You're signed in to this server already."));
        }
        self.put(address, name, username, claim, true)
    }

    /// What was kept by `wait`, while it waits.
    pub fn claim(&self, id: &str) -> Result<Option<String>> {
        if !self.get(id)?.waiting {
            return Ok(None);
        }
        self.secrets.get(&claim_of(id))
    }

    /// It was answered, and not with a sign-in. The server stays, to be signed in to.
    pub fn stop_waiting(&self, id: &str) -> Result<Server> {
        let mut list = self.list.lock().unwrap();
        if let Some(s) = list.iter_mut().find(|s| s.id == id) {
            s.waiting = false;
            self.save(&list)?;
        }
        drop(list);
        self.secrets.remove(&claim_of(id));
        self.get(id)
    }

    fn put(&self, address: Address, name: &str, username: &str, secret: &str, waiting: bool) -> Result<Server> {
        let mut list = self.list.lock().unwrap();
        let old = list.iter().position(|s| s.address == address);
        let id = old.map_or_else(|| format!("{:016x}", rand::rng().random::<u64>()), |i| list[i].id.clone());
        let picture = old.and_then(|i| list[i].picture.clone());
        let server = Server { id, address, name: clean(name), username: username.into(), picture, waiting };
        self.secrets.set(&if waiting { claim_of(&server.id) } else { server.id.clone() }, secret)?;
        match old {
            Some(i) => list[i] = server.clone(),
            None => list.push(server.clone()),
        }
        self.save(&list)?;
        Ok(server)
    }

    /// The name and picture the server goes by now.
    pub fn looks(&self, id: &str, name: &str, picture: Option<String>) -> Result<Server> {
        let name = clean(name);
        let mut list = self.list.lock().unwrap();
        if let Some(i) = list.iter().position(|s| s.id == id) {
            let name = if name.trim().is_empty() { list[i].name.clone() } else { name };
            if list[i].name != name || list[i].picture != picture {
                list[i].name = name;
                list[i].picture = picture;
                self.save(&list)?;
            }
        }
        drop(list);
        self.get(id)
    }

    /// Where the tokens are, for what else has to be kept as safe as they are.
    pub(crate) fn secrets(&self) -> &dyn Secrets {
        &*self.secrets
    }

    pub fn forget_token(&self, id: &str) {
        self.secrets.remove(id);
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let mut list = self.list.lock().unwrap();
        list.retain(|s| s.id != id);
        self.secrets.remove(id);
        self.secrets.remove(&claim_of(id));
        self.save(&list)
    }

    fn save(&self, list: &[Server]) -> Result<()> {
        disk::write(&self.file, &serde_json::to_vec_pretty(list).unwrap_or_default()).map_err(|_| Error::new("store", "The list of servers could not be saved."))
    }
}

/// Kept apart from a token, so it is never taken for one.
fn claim_of(id: &str) -> String {
    format!("{id}-waiting")
}

fn clean(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(80).collect()
}

pub fn signed_out() -> Error {
    Error::new("signed_out", "You're signed out of this server. Sign in again.")
}

#[cfg(test)]
pub mod testing {
    use super::*;
    /// Tokens kept in memory, for tests.
    #[derive(Default)]
    pub struct MemorySecrets(Mutex<std::collections::HashMap<String, String>>);
    impl Secrets for MemorySecrets {
        fn get(&self, id: &str) -> Result<Option<String>> {
            Ok(self.0.lock().unwrap().get(id).cloned())
        }
        fn set(&self, id: &str, token: &str) -> Result<()> {
            self.0.lock().unwrap().insert(id.into(), token.into());
            Ok(())
        }
        fn remove(&self, id: &str) {
            self.0.lock().unwrap().remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_is_kept_and_ends() {
        let folder = std::env::temp_dir().join(format!("fireshare-wait-{:x}", rand::rng().random::<u64>()));
        let file = folder.join("servers.json");
        let servers = Servers::open(&file, Box::new(testing::MemorySecrets::default()));
        let at = || Address::parse("a.example").unwrap();
        let a = servers.wait(at(), "A", "sam", "fsw_one").unwrap();
        assert!(a.waiting && servers.list()[0].waiting);
        assert_eq!(servers.claim(&a.id).unwrap().as_deref(), Some("fsw_one"));
        // What waits is no sign-in.
        assert_eq!(servers.token(&a.id).unwrap_err().code, "signed_out");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("waiting") && !text.contains("fsw_"), "{text}");
        // Asked again, under another name.
        let again = servers.wait(at(), "A", "sam2", "fsw_two").unwrap();
        assert_eq!((again.id.as_str(), servers.list().len(), servers.claim(&a.id).unwrap().as_deref()), (a.id.as_str(), 1, Some("fsw_two")));
        let done = servers.add(at(), "A", "sam2", "fsd_one").unwrap();
        assert!(!done.waiting && servers.claim(&a.id).unwrap().is_none());
        assert_eq!(servers.token(&a.id).unwrap(), "fsd_one");
        // Someone signed in isn't signed out by asking.
        assert_eq!(servers.wait(at(), "A", "else", "fsw_three").unwrap_err().code, "conflict");
        servers.forget_token(&a.id);
        servers.wait(at(), "A", "else", "fsw_three").unwrap();
        assert!(!servers.stop_waiting(&a.id).unwrap().waiting);
        assert!(servers.claim(&a.id).unwrap().is_none());
        // A list from before there was any waiting.
        std::fs::write(&file, r#"[{"id": "1", "address": "https://a.example", "name": "A", "username": "sam"}]"#).unwrap();
        assert!(!Servers::open(&file, Box::new(testing::MemorySecrets::default())).list()[0].waiting);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn servers_are_kept_without_their_tokens() {
        let folder = std::env::temp_dir().join(format!("fireshare-store-{:x}", rand::rng().random::<u64>()));
        let file = folder.join("servers.json");
        let servers = Servers::open(&file, Box::new(testing::MemorySecrets::default()));
        let a = servers.add(Address::parse("a.example").unwrap(), "A\u{7}", "sam", "fsd_one").unwrap();
        servers.add(Address::parse("b.example").unwrap(), "B", "sam", "fsd_two").unwrap();
        let again = servers.add(Address::parse("https://a.example/").unwrap(), "A2", "sam", "fsd_three").unwrap();
        assert_eq!((again.id.as_str(), servers.list().len(), servers.token(&a.id).unwrap().as_str()), (a.id.as_str(), 2, "fsd_three"));
        assert_eq!(a.name, "A");
        assert_eq!(servers.looks(&a.id, "A\n3", Some("one".into())).unwrap().name, "A3");
        let same = servers.looks(&a.id, " ", Some("two".into())).unwrap();
        assert_eq!((same.name.as_str(), same.picture.as_deref()), ("A3", Some("two")));
        let again = servers.add(Address::parse("a.example").unwrap(), "A3", "sam", "fsd_three").unwrap();
        assert_eq!(again.picture.as_deref(), Some("two"));
        assert_eq!(servers.looks(&a.id, "A3", None).unwrap().picture, None);
        assert_eq!(servers.token(&a.id).unwrap(), "fsd_three");
        assert!(servers.looks("none", "A", None).is_err());
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("fsd_"), "{text}");
        assert_eq!(Servers::open(&file, Box::new(testing::MemorySecrets::default())).list(), servers.list());
        servers.remove(&a.id).unwrap();
        assert_eq!(servers.token(&a.id).unwrap_err().code, "signed_out");
        // An address no one could have added doesn't come back from an edited file.
        std::fs::write(&file, text.replace("https://a.example", "http://a.example")).unwrap();
        let list = Servers::open(&file, Box::new(testing::MemorySecrets::default())).list();
        assert!(list.iter().all(|s| s.address.is_encrypted()), "{list:?}");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
