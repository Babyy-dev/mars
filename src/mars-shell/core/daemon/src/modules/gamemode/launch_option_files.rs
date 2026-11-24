use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use super::launch_options;
use super::launch_options::Wrapper;
use super::local_config::LocalConfig;
use super::steam_play::SteamPlay;
use crate::mailbox::CmdError;
use crate::util::steam::installed;

const BACKUP_EXTENSION: &str = "vdf.mars-backup";
const WRITING_EXTENSION: &str = "vdf.mars-writing";
const STEAM_PLAY_FILE: &str = "config/config.vdf";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Counted {
    pub games: usize,
    pub with_mars_game: usize,
    pub ge_by_default: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rewritten {
    pub games: usize,
    pub changed: usize,
}

fn files(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(root.join("userdata"))
        .map(|accounts| {
            accounts
                .flatten()
                .map(|account| account.path().join("config/localconfig.vdf"))
                .filter(|file| file.is_file())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

fn read<Config>(file: &Path, parse: fn(String) -> Option<Config>) -> Result<Config, CmdError> {
    let text = fs::read_to_string(file).map_err(|error| failed("reading", file, &error))?;
    parse(text).ok_or_else(|| {
        CmdError::new(
            "failed",
            format!("{} isn't a KeyValues file", file.display()),
        )
    })
}

fn steam_play(root: &Path) -> Option<Result<SteamPlay, CmdError>> {
    let file = root.join(STEAM_PLAY_FILE);
    file.is_file().then(|| read(&file, SteamPlay::parse))
}

fn failed(doing: &str, file: &Path, error: &io::Error) -> CmdError {
    CmdError::new("failed", format!("{doing} {}: {error}", file.display()))
}

#[must_use]
pub(super) fn counted(root: &Path, ge_proton: Option<&str>) -> Option<Counted> {
    if !root.is_dir() {
        return None;
    }
    let games = installed::launched_app_ids(root);
    let configs: Vec<LocalConfig> = files(root)
        .iter()
        .filter_map(|file| read(file, LocalConfig::parse).ok())
        .collect();
    let with_mars_game = games
        .iter()
        .filter(|app_id| {
            !configs.is_empty()
                && configs.iter().all(|config| {
                    config
                        .launch_options(app_id)
                        .is_some_and(launch_options::runs_mars_game)
                })
        })
        .count();
    let ge_by_default = ge_proton.and_then(|tool| {
        let config = steam_play(root)?.ok()?;
        Some(config.default_tool() == Some(tool))
    });
    Some(Counted {
        games: games.len(),
        with_mars_game,
        ge_by_default,
    })
}

pub(super) fn rewrite(
    root: &Path,
    wrapper: Wrapper,
    ge_proton: Option<&str>,
) -> Result<Rewritten, CmdError> {
    let games = installed::launched_app_ids(root);
    let mut changes = Vec::new();
    for file in files(root) {
        let config = read(&file, LocalConfig::parse)?;
        let text = config.with(&games, wrapper);
        if text != config.text() {
            changes.push((file, text));
        }
    }
    if let (Some(tool), Some(config)) = (ge_proton, steam_play(root)) {
        let config = config?;
        let text = config.with_default(tool, wrapper == Wrapper::Added);
        if text != config.text() {
            changes.push((root.join(STEAM_PLAY_FILE), text));
        }
    }
    for (file, text) in &changes {
        replace(file, text)?;
    }
    Ok(Rewritten {
        games: games.len(),
        changed: changes.len(),
    })
}

fn replace(file: &Path, text: &str) -> Result<(), CmdError> {
    let backup = file.with_extension(BACKUP_EXTENSION);
    if !backup.exists() {
        fs::copy(file, &backup).map_err(|error| failed("backing up", file, &error))?;
    }
    let writing = file.with_extension(WRITING_EXTENSION);
    let permissions = fs::metadata(file)
        .map_err(|error| failed("reading", file, &error))?
        .permissions();
    fs::write(&writing, text).map_err(|error| failed("writing", &writing, &error))?;
    fs::set_permissions(&writing, permissions)
        .map_err(|error| failed("writing", &writing, &error))?;
    fs::rename(&writing, file).map_err(|error| failed("writing", file, &error))
}
