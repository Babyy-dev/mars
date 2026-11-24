use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tokio::sync::watch;

use crate::modules::fileops::mounts::{self, FILE_SYSTEM_LIMIT};
use crate::util::wire_path::path_from_text;
use crate::util::xdg;

#[must_use]
pub(super) fn file() -> PathBuf {
    xdg::state().join("mars/explorer-folder")
}

#[must_use]
pub(super) fn read(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let folder = text.trim_end_matches('\n');
    (!folder.is_empty()).then(|| folder.to_string())
}

pub(super) fn write(file: &Path, folder: &str) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = file.with_extension("partial");
    fs::write(&partial, format!("{folder}\n"))?;
    fs::rename(&partial, file)
}

#[derive(Default)]
pub(super) struct LastFolder {
    pub saved: Option<String>,
    running: Vec<Check>,
}

struct Check {
    path: String,
    stallable_top: Option<PathBuf>,
    is_folder: watch::Receiver<Option<bool>>,
}

pub(super) enum Look {
    Settled(String),
    Checking {
        path: String,
        is_folder: watch::Receiver<Option<bool>>,
    },
}

impl LastFolder {
    #[must_use]
    pub(super) fn new(saved: Option<String>) -> LastFolder {
        LastFolder {
            saved,
            running: Vec::new(),
        }
    }

    pub(super) fn look(&mut self) -> Look {
        let Some(path) = self.saved.clone() else {
            return Look::Settled(home());
        };
        if !path_from_text(&path).is_absolute() {
            return Look::Settled(path);
        }
        self.running.retain(Check::is_running);
        if let Some(look) = self.running.iter().find_map(|check| check.look_at(&path)) {
            return look;
        }
        let check = Check::start(path.clone());
        let is_folder = check.is_folder.clone();
        self.running.push(check);
        Look::Checking { path, is_folder }
    }
}

impl Check {
    fn start(path: String) -> Check {
        let (tell, is_folder) = watch::channel(None);
        let checked = path_from_text(&path);
        let stallable_top = mounts::stallable_top(&checked);
        tokio::task::spawn_blocking(move || {
            tell.send_replace(Some(checked.is_dir()));
        });
        Check {
            path,
            stallable_top,
            is_folder,
        }
    }

    fn is_running(&self) -> bool {
        self.is_folder.borrow().is_none() && self.is_folder.has_changed().is_ok()
    }

    fn look_at(&self, path: &str) -> Option<Look> {
        if self.path == path {
            return Some(Look::Checking {
                path: path.to_string(),
                is_folder: self.is_folder.clone(),
            });
        }
        let top = self.stallable_top.as_ref()?;
        Path::new(path)
            .starts_with(top)
            .then(|| Look::Settled(home()))
    }
}

impl Look {
    pub(super) async fn folder(self) -> String {
        match self {
            Look::Settled(folder) => folder,
            Look::Checking {
                path,
                mut is_folder,
            } => {
                let checked =
                    tokio::time::timeout(FILE_SYSTEM_LIMIT, is_folder.wait_for(Option::is_some))
                        .await;
                if matches!(checked, Ok(Ok(found)) if *found == Some(true)) {
                    path
                } else {
                    home()
                }
            }
        }
    }
}

fn home() -> String {
    xdg::home().to_string_lossy().into_owned()
}
