use std::path::{Path, PathBuf};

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
