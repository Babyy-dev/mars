use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use super::commands::list_failed;
use super::mime_apps_list;
use super::search_path::SearchPath;
use crate::mailbox::CmdError;
use crate::modules::spawn;
use crate::util::desktop::Entry;

const LIST_NAME: &str = "xdg-terminals.list";
const CHOOSER: &str = "xdg-terminal-exec";
const PRINT_ID: &str = "--print-id";
const CATEGORY: &str = "TerminalEmulator";
const ACTION_MARK: char = ':';
const DATA_FOLDER: &str = "xdg-terminal-exec";

#[derive(Default)]
pub(crate) struct ChosenTerminal {
    last: Option<LastChoice>,
}

struct LastChoice {
    lists_changed_at: Vec<Option<SystemTime>>,
    entry: Option<(String, Option<String>)>,
}

impl ChosenTerminal {
    #[must_use]
    pub(crate) fn entry(&mut self) -> Option<(String, Option<String>)> {
        let lists_changed_at = lists_changed_at(&SearchPath::from_env());
        if let Some(last) = self
            .last
            .as_ref()
            .filter(|last| last.lists_changed_at == lists_changed_at)
        {
            return last.entry.clone();
        }
        let entry = chosen_entry();
        self.last = Some(LastChoice {
            lists_changed_at,
            entry: entry.clone(),
        });
        entry
    }
}

fn lists_changed_at(search: &SearchPath) -> Vec<Option<SystemTime>> {
    let config_dirs = [&search.config_home].into_iter().chain(&search.config_dirs);
    let data_dirs = search.data_dirs.iter().map(|dir| dir.join(DATA_FOLDER));
    config_dirs
        .cloned()
        .chain(data_dirs)
        .flat_map(|dir| lists_in(search, &dir))
        .map(|list| {
            fs::metadata(list)
                .and_then(|metadata| metadata.modified())
                .ok()
        })
        .collect()
}

fn lists_in(search: &SearchPath, dir: &Path) -> Vec<PathBuf> {
    search
        .desktops
        .iter()
        .map(|desktop| dir.join(format!("{}-{LIST_NAME}", desktop.to_lowercase())))
        .chain([dir.join(LIST_NAME)])
        .collect()
}

#[must_use]
pub(super) fn is_terminal(entry: &Entry) -> bool {
    entry.categories.iter().any(|category| category == CATEGORY)
}

#[must_use]
pub(super) fn chosen() -> Option<String> {
    chosen_entry().map(|(id, _)| id)
}

#[must_use]
pub(super) fn chosen_entry() -> Option<(String, Option<String>)> {
    let output = match Command::new(CHOOSER).arg(PRINT_ID).output() {
        Ok(output) => output,
        Err(error) => {
            log::warn!("{CHOOSER}: {error}");
            return None;
        }
    };
    if !output.status.success() {
        return None;
    }
    let printed = String::from_utf8(output.stdout).ok()?;
    let (id, action) = match printed.trim().split_once(ACTION_MARK) {
        Some((id, action)) => (
            id,
            Some(action.to_string()).filter(|action| !action.is_empty()),
        ),
        None => (printed.trim(), None),
    };
    (!id.is_empty()).then(|| (id.to_string(), action))
}

pub(super) fn choose(search: &SearchPath, entry: &Entry) -> Result<(), CmdError> {
    let line = match spawn::new_window_action(entry) {
        Some(action) => format!("{}{ACTION_MARK}{action}", entry.id),
        None => entry.id.clone(),
    };
    for path in lists_to_write(search) {
        let kept = read_lines(&path)?;
        let mut text = format!("{line}\n");
        for kept_line in kept.iter().filter(|old| !names(old, &entry.id)) {
            text.push_str(kept_line);
            text.push('\n');
        }
        mime_apps_list::write_text(&text, &path).map_err(|error| list_failed(&path, &error))?;
    }
    Ok(())
}

fn names(line: &str, id: &str) -> bool {
    let line = line.trim();
    line == id
        || line
            .strip_prefix(id)
            .is_some_and(|rest| rest.starts_with(ACTION_MARK))
}

fn lists_to_write(search: &SearchPath) -> Vec<PathBuf> {
    let shadowing = search.desktops.iter().map(|desktop| {
        search
            .config_home
            .join(format!("{}-{LIST_NAME}", desktop.to_lowercase()))
    });
    [search.config_home.join(LIST_NAME)]
        .into_iter()
        .chain(shadowing.filter(|path| path.exists()))
        .collect()
}

fn read_lines(path: &Path) -> Result<Vec<String>, CmdError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text.lines().map(String::from).collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(list_failed(path, &error)),
    }
}
