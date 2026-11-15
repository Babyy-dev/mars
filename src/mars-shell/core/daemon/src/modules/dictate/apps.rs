use std::collections::HashMap;

use crate::util::desktop;

pub(super) struct Look {
    pub name: String,
    pub icon: Option<String>,
}

pub(super) struct AppLooks {
    by_class: HashMap<String, Look>,
}

impl AppLooks {
    pub(super) fn load() -> AppLooks {
        let entries = desktop::all(
            &desktop::data_dirs(),
            &desktop::languages(),
            &desktop::path_dirs(),
        );
        let desktops = desktop::current_desktops();
        let mut by_class: HashMap<String, Look> = HashMap::new();
        for entry in entries.iter().filter(|entry| entry.should_show(&desktops)) {
            let look = || Look {
                name: entry.name.clone(),
                icon: entry.icon.clone(),
            };
            let stem = entry
                .id
                .strip_suffix(".desktop")
                .unwrap_or(&entry.id)
                .to_lowercase();
            let last_part = stem.rsplit('.').next().unwrap_or_default().to_string();
            by_class.entry(stem).or_insert_with(look);
            by_class.entry(last_part).or_insert_with(look);
            if let Some(wm_class) = &entry.wm_class {
                by_class.insert(wm_class.to_lowercase(), look());
            }
        }
        AppLooks { by_class }
    }

    pub(super) fn of_class(&self, window_class: &str) -> Option<&Look> {
        self.by_class.get(&window_class.to_lowercase())
    }
}
