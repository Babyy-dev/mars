use std::env;
use std::path::{Path, PathBuf};

use crate::util::desktop;
use crate::util::xdg;

pub(super) const LIST_NAME: &str = "mimeapps.list";
const DEFAULT_CONFIG_DIRS: &str = "/etc/xdg";

#[derive(Clone, Debug)]
pub(super) struct SearchPath {
    pub config_home: PathBuf,
    pub config_dirs: Vec<PathBuf>,
    pub data_dirs: Vec<PathBuf>,
    pub desktops: Vec<String>,
}

#[derive(Debug)]
pub(super) struct Level {
    pub lists: Vec<PathBuf>,
    pub data_dir: Option<PathBuf>,
}

impl SearchPath {
    #[must_use]
    pub(super) fn from_env() -> SearchPath {
        let config_dirs = env::var("XDG_CONFIG_DIRS")
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_CONFIG_DIRS.into());
        SearchPath {
            config_home: xdg::config(),
            config_dirs: env::split_paths(&config_dirs)
                .filter(|dir| !dir.as_os_str().is_empty())
                .collect(),
            data_dirs: desktop::data_dirs(),
            desktops: desktop::current_desktops(),
        }
    }

    #[must_use]
    pub(super) fn levels(&self) -> Vec<Level> {
        let config_levels = [&self.config_home]
            .into_iter()
            .chain(&self.config_dirs)
            .map(|dir| Level {
                lists: self.lists_in(dir, LIST_NAME),
                data_dir: None,
            });
        let data_levels = self.data_dirs.iter().map(|dir| Level {
            lists: self.lists_in(&dir.join("applications"), LIST_NAME),
            data_dir: Some(dir.clone()),
        });
        config_levels.chain(data_levels).collect()
    }

    #[must_use]
    pub(super) fn user_list(&self) -> PathBuf {
        self.config_home.join(LIST_NAME)
    }

    #[must_use]
    pub(super) fn user_desktop_lists(&self, name: &str) -> Vec<PathBuf> {
        let mut lists = self.lists_in(&self.config_home, name);
        lists.pop();
        lists
    }

    #[must_use]
    pub(super) fn lists_in(&self, dir: &Path, name: &str) -> Vec<PathBuf> {
        self.desktops
            .iter()
            .map(|desktop| dir.join(format!("{}-{name}", desktop.to_lowercase())))
            .chain([dir.join(name)])
            .collect()
    }
}
