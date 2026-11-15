use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tokio::fs;

use crate::hub::{Follower, Hub};

const PREFS_TOPIC: &str = "ui.prefs";
const KEY_PREFIX: &str = "media.";

async fn saved(file: &Path) -> Map<String, Value> {
    let Ok(text) = fs::read_to_string(file).await else {
        return Map::new();
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(saved)) => saved,
        _ => Map::new(),
    }
}

fn media_prefs(hub: &Hub) -> Map<String, Value> {
    let Some(Value::Object(prefs)) = hub.get(PREFS_TOPIC) else {
        return Map::new();
    };
    prefs
        .into_iter()
        .filter_map(|(key, value)| Some((key.strip_prefix(KEY_PREFIX)?.to_string(), value)))
        .collect()
}

pub(super) struct Prefs {
    file: PathBuf,
    follower: Follower,
    written: Map<String, Value>,
}

impl Prefs {
    pub(super) async fn load(hub: &Hub, file: PathBuf) -> Prefs {
        let follower = hub.follow(&[PREFS_TOPIC]);
        let written = saved(&file).await;
        let set_since_start = media_prefs(hub);
        let missing: Map<String, Value> = written
            .iter()
            .filter(|(key, _)| !set_since_start.contains_key(*key))
            .map(|(key, value)| (format!("{KEY_PREFIX}{key}"), value.clone()))
            .collect();
        if !missing.is_empty() {
            hub.merge_state(PREFS_TOPIC, &Value::Object(missing));
        }
        Prefs {
            file,
            follower,
            written,
        }
    }

    pub(super) async fn changed(&mut self) {
        self.follower.changed_topics().await;
    }

    pub(super) async fn save_if_changed(&mut self, hub: &Hub) {
        let current = media_prefs(hub);
        let changed = current
            .iter()
            .any(|(key, value)| self.written.get(key) != Some(value));
        if !changed {
            return;
        }
        let mut merged = saved(&self.file).await;
        merged.extend(current);
        if let Err(e) = self.write(&merged).await {
            log::warn!("media: saving {}: {e}", self.file.display());
        }
        self.written = merged;
    }

    async fn write(&self, prefs: &Map<String, Value>) -> io::Result<()> {
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir).await?;
        }
        let text = serde_json::to_string(prefs).expect("a JSON object serialises");
        fs::write(&self.file, text).await
    }
}
