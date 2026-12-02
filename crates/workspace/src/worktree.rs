use std::collections::HashMap;
use std::fs::{self, FileType};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// A shared index of directory entries. File contents are read on demand.
#[derive(Clone, Debug, Default)]
pub struct Worktree(Arc<Mutex<HashMap<PathBuf, (SystemTime, Arc<[Entry]>)>>>);

#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: FileType,
}

impl Worktree {
    pub fn entries(&self, path: &Path) -> io::Result<Arc<[Entry]>> {
        let mut directories = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let metadata = fs::metadata(path)?;
        let modified = metadata.modified().ok();
        if let Some((cached, entries)) = directories.get(path)
            && Some(*cached) == modified
            && metadata.is_dir()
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
            directories.insert(path.to_path_buf(), (modified, Arc::clone(&entries)));
        }
        Ok(entries)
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
            &shared, std::slice::from_ref(&root), "needle", Default::default(),
        );
        assert_eq!(results.hits[0].path, added);
        assert!(Arc::ptr_eq(&untouched, &tree.entries(&other).unwrap()));

        fs::remove_file(&added).unwrap();
        assert!(tree.entries(&root).unwrap().iter().all(|entry| entry.path != added));
    }
}
