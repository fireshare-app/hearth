//! The app's own small files, which have to survive a PC that goes off at any moment: each is
//! written beside its old self and is on the disk before it takes that one's place. A second copy
//! stands in for one that can't be read, and that one is kept, so nothing is lost for good.
use serde::de::DeserializeOwned;
use std::io::Write;
use std::path::{Path, PathBuf};

fn beside(file: &Path, ending: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

fn parsed<T: DeserializeOwned>(file: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
}

/// What is in the file. None when there is none, or when neither it nor its copy makes sense.
pub fn read<T: DeserializeOwned>(file: &Path) -> Option<T> {
    if matches!(std::fs::metadata(file), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return None;
    }
    parsed(file).or_else(|| {
        // The next save takes its place, and something may still be got out of it by hand.
        let _ = std::fs::copy(file, beside(file, ".bad"));
        parsed(&beside(file, ".bak"))
    })
}

/// Only for its owner to read, where a system has that.
pub fn write(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = beside(file, ".new");
    let _ = std::fs::remove_file(&new);
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    let mut to = how.open(&new)?;
    to.write_all(bytes)?;
    to.sync_all()?;
    drop(to);
    std::fs::rename(&new, file)?;
    let _ = std::fs::copy(file, beside(file, ".bak"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_went_bad_is_read_from_its_copy() {
        let folder = std::env::temp_dir().join(format!("fireshare-disk-{:x}", rand::random::<u64>()));
        let file = folder.join("list.json");
        assert_eq!(read::<Vec<u32>>(&file), None);
        write(&file, b"[1]").unwrap();
        write(&file, b"[1, 2]").unwrap();
        assert_eq!(read::<Vec<u32>>(&file), Some(vec![1, 2]));
        std::fs::write(&file, "[1, ").unwrap();
        assert_eq!(read::<Vec<u32>>(&file), Some(vec![1, 2]));
        assert_eq!(std::fs::read(folder.join("list.json.bad")).unwrap(), b"[1, ");
        std::fs::write(folder.join("list.json.bak"), "").unwrap();
        assert_eq!(read::<Vec<u32>>(&file), None);
        // One that was taken away is gone, whatever the copy says.
        write(&file, b"[3]").unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!(read::<Vec<u32>>(&file), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
