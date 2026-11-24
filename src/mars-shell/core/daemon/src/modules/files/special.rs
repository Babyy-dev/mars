use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};

use super::listing::Entry;
use super::order::Order;
use crate::util::xdg;

pub(crate) struct SpecialDirs {
    home: PathBuf,
    dirs: Vec<(String, PathBuf)>,
}

impl SpecialDirs {
    #[must_use]
    pub(crate) fn read() -> SpecialDirs {
        let home = xdg::home();
        let dirs = xdg::user_dirs()
            .into_iter()
            .filter(|dir| dir.path != home)
            .map(|dir| (dir.key.to_lowercase(), dir.path))
            .collect();
        SpecialDirs { home, dirs }
    }

    #[must_use]
    fn key_of(&self, path: &Path) -> Option<&str> {
        self.dirs
            .iter()
            .find(|(_, dir)| dir == path)
            .map(|(key, _)| key.as_str())
    }

    pub(crate) fn mark(&self, row: &mut Value) {
        if row["kind"] != "folder" {
            return;
        }
        let key = row["path"]
            .as_str()
            .and_then(|path| self.key_of(Path::new(path)));
        if let Some(key) = key {
            row["special"] = json!(key);
        }
    }

    pub(super) fn sort(&self, folder: &Path, order: Order, entries: &mut [&Entry]) {
        order.sort(entries);
        if folder == self.home && order.is_default() {
            entries.sort_by_key(|entry| {
                self.key_of(&folder.join(&entry.name)).is_none() || !entry.is_folder()
            });
        }
    }
}

struct Stamped {
    modified: Option<SystemTime>,
    dirs: SpecialDirs,
}

#[derive(Default)]
pub(super) struct SpecialDirsCache {
    read: Option<Stamped>,
}

impl SpecialDirsCache {
    pub(super) fn current(&mut self) -> &SpecialDirs {
        let modified = fs::metadata(xdg::user_dirs_file())
            .and_then(|metadata| metadata.modified())
            .ok();
        let read = match self.read.take() {
            Some(read) if read.modified == modified => read,
            _ => Stamped {
                modified,
                dirs: SpecialDirs::read(),
            },
        };
        &self.read.insert(read).dirs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs() -> SpecialDirs {
        SpecialDirs {
            home: PathBuf::from("/h"),
            dirs: vec![
                ("documents".to_string(), PathBuf::from("/h/Docs")),
                ("download".to_string(), PathBuf::from("/h/Down")),
            ],
        }
    }

    #[test]
    fn marks_only_folders_at_a_configured_path() {
        let dirs = dirs();
        let mut folder = json!({"kind": "folder", "path": "/h/Docs"});
        dirs.mark(&mut folder);
        assert_eq!(folder["special"], "documents");
        let mut file = json!({"kind": "text", "path": "/h/Docs"});
        dirs.mark(&mut file);
        assert!(file.get("special").is_none());
        let mut other = json!({"kind": "folder", "path": "/h/Other"});
        dirs.mark(&mut other);
        assert!(other.get("special").is_none());
    }
}
