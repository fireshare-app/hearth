//! Keeping the drive from filling up. The oldest session goes to make room for a new one,
//! and when none may, the recording is stopped while there still is space to spare.
use super::library::{Item, Kind, Library};
use std::path::Path;

pub const GB: u64 = 1_000_000_000;

/// The drive the recordings are on. Tests have one of their own.
pub trait Drive {
    /// None when it can't be asked, because it was unplugged, say.
    fn free(&self, folder: &Path) -> Option<u64>;
    fn delete(&self, file: &Path) -> std::io::Result<()>;
}

pub struct RealDrive;
impl Drive for RealDrive {
    fn free(&self, folder: &Path) -> Option<u64> {
        super::windows::drive(folder).map(|(free, _)| free)
    }
    fn delete(&self, file: &Path) -> std::io::Result<()> {
        std::fs::remove_file(file)
    }
}

pub struct Rules {
    pub make_room: bool,
    /// In bytes, as the next.
    pub reserve: u64,
    pub limit: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub struct Outcome {
    pub deleted: Vec<Item>,
    /// There is less left than should be kept free, and nothing may go.
    pub full: bool,
}

/// Whether a file may be deleted to make room. All of it has to hold.
fn may_go(library: &Library, item: &Item, busy: &[u64]) -> bool {
    if item.kind != Kind::Session || !item.made || item.kept || item.open || busy.contains(&item.id) {
        return false;
    }
    let path = library.path(item);
    // Its real place, with links followed, has to be among the sessions.
    let inside = match (path.canonicalize(), library.root().canonicalize()) {
        (Ok(real), Ok(root)) => real.starts_with(root.join(Kind::Session.folder())),
        _ => false,
    };
    inside && std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
}

pub fn make_room(library: &mut Library, drive: &dyn Drive, rules: &Rules, busy: &[u64]) -> Outcome {
    let mut out = Outcome { deleted: vec![], full: false };
    // Those that couldn't be deleted: open in another program, or not ours to delete.
    let mut stuck = busy.to_vec();
    loop {
        let Some(free) = drive.free(library.root()) else { return out };
        // One being written has the size it has now.
        let size = |i: &Item| if i.open { std::fs::metadata(library.path(i)).map_or(0, |m| m.len()) } else { i.size };
        let used: u64 = library.items().iter().map(size).sum();
        let short = free < rules.reserve;
        if !short && rules.limit.is_none_or(|limit| used <= limit) {
            return out;
        }
        // Nothing is deleted for a recording that wouldn't fit after it either.
        if short && rules.make_room && free + library.items().iter().filter(|i| may_go(library, i, &stuck)).map(|i| i.size).sum::<u64>() < rules.reserve {
            out.full = true;
            return out;
        }
        let oldest = if rules.make_room { library.items().iter().filter(|i| may_go(library, i, &stuck)).min_by_key(|i| (i.when, i.id)).cloned() } else { None };
        let Some(item) = oldest else {
            // Over the limit alone is no reason to stop someone's recording.
            out.full = short;
            return out;
        };
        if drive.delete(&library.path(&item)).is_ok() {
            library.forget(item.id);
            out.deleted.push(item);
        } else {
            stuck.push(item.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::library::{place, testing::{folder, session}};
    use super::*;
    use std::cell::{Cell, RefCell};

    struct Pretend {
        free: Cell<u64>,
        /// Files that can't be deleted.
        held: RefCell<Vec<String>>,
        gone: Cell<bool>,
    }
    impl Pretend {
        fn new(free: u64) -> Pretend {
            Pretend { free: Cell::new(free), held: Default::default(), gone: Cell::new(false) }
        }
    }
    impl Drive for Pretend {
        fn free(&self, _: &Path) -> Option<u64> {
            (!self.gone.get()).then(|| self.free.get())
        }
        fn delete(&self, file: &Path) -> std::io::Result<()> {
            if self.held.borrow().iter().any(|h| file.to_string_lossy().contains(h.as_str())) {
                return Err(std::io::ErrorKind::PermissionDenied.into());
            }
            self.free.set(self.free.get() + std::fs::metadata(file)?.len());
            std::fs::remove_file(file)
        }
    }

    const RULES: Rules = Rules { make_room: true, reserve: 100, limit: None };
    fn ids(o: &Outcome) -> Vec<u64> {
        o.deleted.iter().map(|i| i.id).collect()
    }

    #[test]
    fn the_oldest_goes_first_and_only_as_many_as_needed() {
        let data = folder("space");
        let mut l = Library::open(&data.join("l.json"), &data.join("v"));
        let [new, old, middle] = [("A", 300), ("B", 100), ("C", 200)].map(|(g, when)| session(&mut l, g, when, 30));
        let drive = Pretend::new(100);
        assert_eq!(make_room(&mut l, &drive, &RULES, &[]), Outcome { deleted: vec![], full: false });
        drive.free.set(45);
        let o = make_room(&mut l, &drive, &RULES, &[]);
        assert_eq!((ids(&o), o.full), (vec![old, middle], false));
        assert!(l.get(new).is_ok() && l.get(old).is_err());
        // It says so when there is no more to delete, and not when it isn't meant to delete.
        drive.free.set(10);
        let o = make_room(&mut l, &drive, &RULES, &[]);
        assert_eq!((ids(&o), o.full), (vec![], true));
        // What wouldn't be enough isn't deleted for nothing.
        assert!(l.get(new).is_ok());
        drive.free.set(70);
        let o = make_room(&mut l, &drive, &RULES, &[]);
        assert_eq!((ids(&o), o.full), (vec![new], false));
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn what_never_goes() {
        let data = folder("never");
        let root = data.join("v");
        let mut l = Library::open(&data.join("l.json"), &root);
        let [kept, uploading, edited] = [1, 2, 3].map(|when| session(&mut l, "A", when, 30));
        l.change(kept, |i| i.kept = true).unwrap();
        // Being recorded, a clip, and one this app didn't make.
        let path = place(&root, Kind::Session, "A", "now").unwrap();
        std::fs::write(&path, [1; 30]).unwrap();
        l.begin(Kind::Session, "A", &path, 4);
        let path = place(&root, Kind::Clip, "A", "clip").unwrap();
        std::fs::write(&path, [1; 30]).unwrap();
        let clip = l.begin(Kind::Clip, "A", &path, 0);
        l.end(clip, 5.0);
        std::fs::write(root.join("sessions/A/theirs.mp4"), [1; 30]).unwrap();
        l.look();
        // Any one of them would be enough.
        let drive = Pretend::new(90);
        let o = make_room(&mut l, &drive, &RULES, &[uploading, edited]);
        assert_eq!((ids(&o), o.full, l.items().len()), (vec![], true, 6));
        // Nor does anything when that's turned off.
        let off = Rules { make_room: false, ..RULES };
        assert!(make_room(&mut l, &drive, &off, &[]).full);
        assert_eq!(l.items().len(), 6);
        // One that can't be deleted is passed over.
        drive.held.borrow_mut().push("at 2".into());
        let o = make_room(&mut l, &drive, &RULES, &[]);
        assert_eq!((ids(&o), o.full), (vec![edited], false));
        assert!(l.get(uploading).is_ok());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_link_that_leads_out() {
        let data = folder("link");
        let (root, outside) = (data.join("v"), data.join("outside"));
        let mut l = Library::open(&data.join("l.json"), &root);
        let id = session(&mut l, "A", 1, 30);
        // The game's folder is swapped for a link to another one that holds such a file.
        std::fs::rename(root.join("sessions/A"), &outside).unwrap();
        #[cfg(windows)]
        let linked = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(root.join("sessions").join("A")).arg(&outside).output().is_ok_and(|o| o.status.success());
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&outside, root.join("sessions/A")).is_ok();
        assert!(linked && l.path(l.get(id).unwrap()).exists());
        let o = make_room(&mut l, &Pretend::new(90), &RULES, &[]);
        assert_eq!((ids(&o), o.full), (vec![], true));
        assert!(outside.join("at 1.mp4").exists());
        #[cfg(windows)]
        std::fs::remove_dir(root.join("sessions").join("A")).unwrap();
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn over_the_limit_is_no_reason_to_stop() {
        let data = folder("limit");
        let mut l = Library::open(&data.join("l.json"), &data.join("v"));
        let [a, b] = [1, 2].map(|when| session(&mut l, "A", when, 30));
        let rules = Rules { limit: Some(40), ..RULES };
        let drive = Pretend::new(5000);
        let o = make_room(&mut l, &drive, &rules, &[]);
        assert_eq!((ids(&o), o.full), (vec![a], false));
        l.change(b, |i| i.kept = true).unwrap();
        let tight = Rules { limit: Some(10), ..RULES };
        assert_eq!(make_room(&mut l, &drive, &tight, &[]), Outcome { deleted: vec![], full: false });
        // A drive that is gone says nothing: the recording itself will.
        drive.gone.set(true);
        assert_eq!(make_room(&mut l, &drive, &tight, &[]), Outcome { deleted: vec![], full: false });
        std::fs::remove_dir_all(data).unwrap();
    }
}
