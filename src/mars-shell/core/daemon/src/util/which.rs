use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};

use rustix::fs::Access;

const DEFAULT_PATH: &str = "/bin:/usr/bin";

#[must_use]
pub(crate) fn which(command: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH").map(|path| path.to_string_lossy().into_owned());
    which_in(command, path.as_deref())
}

fn which_in(command: &str, path: Option<&str>) -> Option<PathBuf> {
    let (dir, name) = if let Some(slash) = command.rfind('/') {
        (Some(&command[..slash.max(1)]), &command[slash + 1..])
    } else {
        (None, command)
    };
    let dirs: Vec<&str> = if let Some(dir) = dir {
        vec![dir]
    } else {
        let path = path.unwrap_or(DEFAULT_PATH);
        if path.is_empty() {
            return None;
        }
        path.split(':').collect()
    };
    let mut seen = HashSet::new();
    dirs.into_iter()
        .filter(|dir| seen.insert(*dir))
        .map(|dir| {
            if dir.is_empty() {
                PathBuf::from(name)
            } else {
                Path::new(dir).join(name)
            }
        })
        .find(|candidate| is_executable_file(candidate))
}

fn is_executable_file(path: &Path) -> bool {
    path.exists()
        && rustix::fs::access(path, Access::EXISTS | Access::EXEC_OK).is_ok()
        && !path.is_dir()
}
