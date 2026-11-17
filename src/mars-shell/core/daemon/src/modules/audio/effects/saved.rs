use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::process;

use serde::{Deserialize, Serialize};

use super::rack::{Preset, Stage};

const LOUDEST_ALLOWED: f64 = 1.53;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Tuning {
    pub preset: String,
    pub rack: Vec<Stage>,
    pub balance: f64,
    pub loud: bool,
    pub boost: f64,
    pub hear: bool,
}

impl Default for Tuning {
    fn default() -> Tuning {
        Tuning {
            preset: Preset::Flat.to_string(),
            rack: Vec::new(),
            balance: 0.0,
            loud: false,
            boost: 0.0,
            hear: false,
        }
    }
}

impl Tuning {
    #[must_use]
    pub(super) fn loudest(&self) -> f64 {
        if self.loud { LOUDEST_ALLOWED } else { 1.0 }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Saved {
    devices: BTreeMap<String, Tuning>,
    presets: BTreeMap<String, Vec<Stage>>,
    order: Vec<String>,
}

impl Saved {
    pub(super) fn load(path: &Path) -> Saved {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub(super) fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let temporary = path.with_extension(format!("{}.tmp", process::id()));
        fs::write(&temporary, text)?;
        fs::rename(&temporary, path)
    }

    #[must_use]
    pub(super) fn tuning(&self, device: &str) -> Tuning {
        self.devices.get(device).cloned().unwrap_or_default()
    }

    pub(super) fn keep(&mut self, device: String, tuning: Tuning) {
        if tuning == Tuning::default() {
            self.devices.remove(&device);
        } else {
            self.devices.insert(device, tuning);
        }
    }

    #[must_use]
    pub(super) fn preset_rack(&self, name: &str) -> Option<Vec<Stage>> {
        match name.parse::<Preset>() {
            Ok(preset) => Some(preset.rack()),
            Err(_) => self.presets.get(name).cloned(),
        }
    }

    #[must_use]
    pub(super) fn edited(&self, tuning: &Tuning) -> bool {
        self.preset_rack(&tuning.preset).as_ref() != Some(&tuning.rack)
    }

    #[must_use]
    pub(super) fn own_presets(&self) -> Vec<&str> {
        self.presets.keys().map(String::as_str).collect()
    }

    #[must_use]
    pub(super) fn preset_order(&self) -> Vec<String> {
        let own = self.presets.keys();
        let mut names: Vec<String> = Preset::ALL
            .iter()
            .map(Preset::to_string)
            .chain(own.filter(|name| name.parse::<Preset>().is_err()).cloned())
            .collect();
        names.sort_by_key(|name| {
            let place = self.order.iter().position(|placed| placed == name);
            place.unwrap_or(self.order.len())
        });
        names
    }

    pub(super) fn place_preset(&mut self, name: &str, before: Option<&str>) -> bool {
        let mut names = self.preset_order();
        let Some(from) = names.iter().position(|placed| placed == name) else {
            return false;
        };
        let moved = names.remove(from);
        let to = match before {
            Some(next) => names.iter().position(|placed| placed == next),
            None => Some(names.len()),
        };
        let Some(to) = to else {
            return false;
        };
        names.insert(to, moved);
        self.order = names;
        true
    }

    pub(super) fn keep_preset(&mut self, name: String, rack: Vec<Stage>) {
        self.presets.insert(name, rack);
    }

    pub(super) fn forget_preset(&mut self, name: &str) -> bool {
        self.order.retain(|placed| placed != name);
        self.presets.remove(name).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_own_preset_is_found_by_name_and_a_built_in_wins() {
        let mut saved = Saved::default();
        saved.keep_preset("Desk".into(), Preset::Clear.rack());
        saved.keep_preset("warm".into(), Vec::new());
        assert_eq!(saved.preset_rack("Desk"), Some(Preset::Clear.rack()));
        assert_eq!(saved.preset_rack("warm"), Some(Preset::Warm.rack()));
        assert_eq!(saved.preset_rack("gone"), None);
    }

    #[test]
    fn presets_keep_the_order_they_were_put_in() {
        let mut saved = Saved::default();
        saved.keep_preset("Desk".into(), Preset::Clear.rack());
        assert_eq!(
            saved.preset_order(),
            [
                "warm",
                "clear",
                "headphones",
                "voice",
                "clean",
                "flat",
                "Desk"
            ]
        );
        assert!(saved.place_preset("Desk", Some("clear")));
        assert!(saved.place_preset("warm", None));
        saved.keep_preset("Attic".into(), Vec::new());
        assert_eq!(
            saved.preset_order(),
            [
                "Desk",
                "clear",
                "headphones",
                "voice",
                "clean",
                "flat",
                "warm",
                "Attic"
            ]
        );
        assert!(!saved.place_preset("gone", None));
        assert!(!saved.place_preset("Desk", Some("gone")));
        assert!(!saved.place_preset("Desk", Some("Desk")));
        saved.forget_preset("Desk");
        assert_eq!(
            saved.preset_order().first().map(String::as_str),
            Some("clear")
        );
    }

    #[test]
    fn a_tuning_back_to_flat_is_not_kept() {
        let mut saved = Saved::default();
        saved.keep("speaker".into(), Tuning::default());
        assert!(saved.devices.is_empty());
        let edited = Tuning {
            preset: "gone".into(),
            ..Tuning::default()
        };
        assert!(saved.edited(&edited));
    }
}
