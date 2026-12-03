use std::collections::HashMap;
use std::fs::{self, FileType};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// What is remembered about a folder.
///
/// The time the folder was changed, the time the listing was taken, and the
/// listing itself.
type Listing = (SystemTime, SystemTime, Arc<[Entry]>);

/// A shared index of directory entries. File contents are read on demand.
#[derive(Clone, Debug, Default)]
pub struct Worktree(Arc<Mutex<HashMap<PathBuf, Listing>>>);

#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: FileType,
}

impl Worktree {
    /// How long the time of a folder is taken to be a sign.
    ///
    /// The system does not write the time of a folder down at once: a file
    /// that is put in a folder that was made a moment ago can leave the time
    /// of the folder as it was. For the first moments after a listing was
    /// taken the number of things in the folder is counted as well: one more
    /// file is one more file, whatever the time of the folder says.
    const TRUST: Duration = Duration::from_millis(1000);

    pub fn entries(&self, path: &Path) -> io::Result<Arc<[Entry]>> {
        let mut directories = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let metadata = fs::metadata(path)?;
        let modified = metadata.modified().ok();
        if let Some((cached, taken, entries)) = directories.get(path)
            && Some(*cached) == modified
            && metadata.is_dir()
            && !self.may_have_changed(path, *taken, entries.len())?
        {
            return Ok(Arc::clone(entries));
        }
        directories.remove(path);
        let entries: Arc<[Entry]> = fs::read_dir(path)?
            .map(|entry| {
                let entry = entry?;
                Ok(Entry {
                    path: entry.path(),
                    kind: entry.file_type()?,
                })
            })
            .collect::<io::Result<Vec<_>>>()?
            .into();
        if let Some(modified) = modified {
            directories.insert(
                path.to_path_buf(),
                (modified, SystemTime::now(), Arc::clone(&entries)),
            );
        }
        Ok(entries)
    }

    /// Whether the folder may hold something else than what is cached.
    ///
    /// The time of the folder is the sign that is used, but it is not written
    /// down at once: a file that is put in a folder that was made a moment ago
    /// can leave the time of the folder as it was, and the listing that is
    /// cached stays in force although it is wrong. For the first moments after
    /// a listing was taken the number of things in the folder is counted as
    /// well: one more file is one more file.
    fn may_have_changed(&self, path: &Path, taken: SystemTime, count: usize) -> io::Result<bool> {
        let trusted = taken.elapsed().is_ok_and(|age| age >= Self::TRUST);
        if trusted {
            return Ok(false);
        }
        Ok(fs::read_dir(path)?.count() != count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_listings_and_refresh_a_changed_directory() {
        let root = crate::testing::scratch_dir("worktree-shared");
        let other = root.join("other");
        fs::create_dir(&other).unwrap();
        let tree = Worktree::default();
        let shared = tree.clone();
        let original = tree.entries(&root).unwrap();
        let untouched = tree.entries(&other).unwrap();
        assert!(Arc::ptr_eq(&original, &shared.entries(&root).unwrap()));

        let added = root.join("added.txt");
        fs::write(&added, "needle").unwrap();
        let results = crate::search::search_worktree(
            &shared,
            std::slice::from_ref(&root),
            "needle",
            Default::default(),
        );
        assert!(
            !results.hits.is_empty(),
            "the file that was just put in is found"
        );
        assert_eq!(results.hits[0].path, added);
        assert!(Arc::ptr_eq(&untouched, &tree.entries(&other).unwrap()));

        fs::remove_file(&added).unwrap();
        assert!(
            tree.entries(&root)
                .unwrap()
                .iter()
                .all(|entry| entry.path != added)
        );
    }
}
