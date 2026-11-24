use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::util::{wire_path, xdg};

const MOST_APPS: usize = 64;
const MOST_VIEWS: usize = 256;
const MOST_FOLDERS: usize = 16;
const DEFAULT_VIEW: &str = "list";
const DEFAULT_ORDER: &str = "name";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct AppMemory {
    #[serde(default, with = "wire_path::maybe")]
    pub folder: Option<PathBuf>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub used: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct FolderUse {
    #[serde(with = "wire_path::one")]
    path: PathBuf,
    used: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Views(Vec<(String, String)>);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Memory {
    #[serde(default)]
    apps: BTreeMap<String, AppMemory>,
    #[serde(default)]
    views: Views,
    #[serde(default)]
    folders: Vec<FolderUse>,
    #[serde(default = "default_order")]
    order: String,
    #[serde(default)]
    hidden: bool,
}

fn default_order() -> String {
    DEFAULT_ORDER.to_string()
}

impl Default for Memory {
    fn default() -> Memory {
        Memory {
            apps: BTreeMap::new(),
            views: Views::default(),
            folders: Vec::new(),
            order: default_order(),
            hidden: false,
        }
    }
}

#[must_use]
pub(super) fn file() -> PathBuf {
    xdg::state().join("mars/picker.json")
}

impl Memory {
    #[must_use]
    pub(super) fn read(path: &Path) -> Memory {
        let Ok(text) = fs::read_to_string(path) else {
            return Memory::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            log::warn!(
                "files: {} is not readable ({error}); starting over",
                path.display()
            );
            Memory::default()
        })
    }

    pub(super) fn write(&self, path: &Path) -> io::Result<()> {
        let text = serde_json::to_string(self).map_err(io::Error::other)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let partial = path.with_extension("json.partial");
        fs::write(&partial, text)?;
        fs::rename(&partial, path)
    }

    #[must_use]
    pub(super) fn app(&self, key: &str) -> Option<&AppMemory> {
        self.apps.get(key)
    }

    pub(super) fn remember_app(&mut self, key: &str, app: AppMemory) {
        self.apps.insert(key.to_string(), app);
        while self.apps.len() > MOST_APPS {
            let oldest = self
                .apps
                .iter()
                .min_by_key(|(_, app)| app.used)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                self.apps.remove(&oldest);
            }
        }
    }

    pub(super) fn remember_folder(&mut self, path: &Path, used: i64) {
        self.folders.retain(|known| known.path != path);
        self.folders.insert(
            0,
            FolderUse {
                path: path.to_path_buf(),
                used,
            },
        );
        self.folders.truncate(MOST_FOLDERS);
    }

    #[must_use]
    pub(super) fn recent_folders(&self) -> Vec<PathBuf> {
        self.folders
            .iter()
            .map(|known| known.path.clone())
            .collect()
    }

    #[must_use]
    pub(super) fn view(&self, folder: &str) -> &str {
        self.views
            .0
            .iter()
            .find(|(path, _)| path == folder)
            .map_or(DEFAULT_VIEW, |(_, view)| view.as_str())
    }

    pub(super) fn set_view(&mut self, folder: &str, view: &str) {
        self.views.0.retain(|(path, _)| path != folder);
        self.views.0.push((folder.to_string(), view.to_string()));
        let over = self.views.0.len().saturating_sub(MOST_VIEWS);
        self.views.0.drain(..over);
    }

    #[must_use]
    pub(super) fn order(&self) -> &str {
        &self.order
    }

    pub(super) fn set_order(&mut self, order: &str) {
        order.clone_into(&mut self.order);
    }

    #[must_use]
    pub(super) fn hidden_shown(&self) -> bool {
        self.hidden
    }

    pub(super) fn set_hidden_shown(&mut self, shown: bool) {
        self.hidden = shown;
    }
}

impl Serialize for Views {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (folder, view) in &self.0 {
            map.serialize_entry(folder, view)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Views {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Views, D::Error> {
        deserializer.deserialize_map(ViewsInFileOrder)
    }
}

struct ViewsInFileOrder;

impl<'de> Visitor<'de> for ViewsInFileOrder {
    type Value = Views;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an object of folder paths to views")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut access: M) -> Result<Views, M::Error> {
        let mut views = Vec::new();
        while let Some(entry) = access.next_entry::<String, String>()? {
            views.push(entry);
        }
        Ok(Views(views))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_keep_their_order_and_the_oldest_goes_first() {
        let mut memory = Memory::default();
        for at in 0..=MOST_VIEWS {
            memory.set_view(&format!("/f{at}"), "grid");
        }
        memory.set_view("/f1", "columns");
        let text = serde_json::to_string(&memory).unwrap();
        let back: Memory = serde_json::from_str(&text).unwrap();
        assert_eq!(back, memory);
        assert_eq!(back.view("/f0"), DEFAULT_VIEW);
        assert_eq!(back.views.0.last().unwrap().0, "/f1");
        assert_eq!(back.views.0.len(), MOST_VIEWS);
    }

    #[test]
    fn folders_come_newest_first_without_repeats_and_stop_at_the_cap() {
        let mut memory = Memory::default();
        for at in 0..=MOST_FOLDERS {
            memory.remember_folder(Path::new(&format!("/f{at}")), 1);
        }
        memory.remember_folder(Path::new("/f3"), 2);
        let folders = memory.recent_folders();
        assert_eq!(folders.len(), MOST_FOLDERS);
        assert_eq!(folders[0], Path::new("/f3"));
        assert_eq!(folders[1], Path::new(&format!("/f{MOST_FOLDERS}")));
        assert!(!folders.contains(&PathBuf::from("/f0")));
    }

    #[test]
    fn the_least_recently_used_app_is_forgotten() {
        let mut memory = Memory::default();
        for used in 0..=i64::try_from(MOST_APPS).unwrap() {
            let app = AppMemory {
                used: used + 10,
                ..AppMemory::default()
            };
            memory.remember_app(&format!("app:{used}"), app);
        }
        assert!(memory.app("app:0").is_none());
        assert!(memory.app("app:1").is_some());
    }
}
