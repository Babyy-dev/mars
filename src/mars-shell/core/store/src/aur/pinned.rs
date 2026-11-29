use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;

use thiserror::Error;

use crate::plan::user_folder;

const AUR_GIT_URL: &str = "https://aur.archlinux.org";
const CLONES_FOLDER: &str = "mars/store/aur";
const GIT: &str = "git";
const GIT_SETTINGS: [&str; 10] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "protocol.allow=never",
    "-c",
    "protocol.https.allow=always",
    "-c",
    "http.lowSpeedLimit=1000",
    "-c",
    "http.lowSpeedTime=20",
];
const FRESH_FOR: Duration = Duration::from_mins(10);
const MOST_FILE_BYTES: u64 = 256 * 1024;
const MOST_FILES: usize = 40;
const COMMIT_LENGTH: usize = 40;
const LONGEST_NAME: usize = 128;
const NAME_MARKS: &[u8] = b"@._+";
const BUILD_SCRIPT: &str = "PKGBUILD";
const INSTALL_SCRIPT_SUFFIX: &str = ".install";
const SOURCE_INFO: &str = ".SRCINFO";
const GIT_FOLDER: &str = ".git";
const PART_SUFFIX: &str = ".part";

pub(crate) struct Pinned {
    pub(crate) commit: String,
    folder: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScriptFile {
    pub(crate) name: String,
    pub(crate) text: String,
}

#[derive(Debug, Error)]
pub(crate) enum PinError {
    #[error("{0:?} is not an AUR package name")]
    BadName(String),
    #[error("running git: {0}")]
    Start(#[source] io::Error),
    #[error("git couldn't fetch {base} from the AUR: {said}")]
    Clone { base: String, said: String },
    #[error("git gave {0:?}, not a commit")]
    BadCommit(String),
    #[error("keeping the copy of {base}: {source}")]
    Keep {
        base: String,
        #[source]
        source: io::Error,
    },
}

impl Pinned {
    pub(crate) fn fetched(base: &str) -> Result<Pinned, PinError> {
        if !is_package_name(base) {
            return Err(PinError::BadName(base.to_string()));
        }
        let folder = user_folder("XDG_CACHE_HOME", ".cache")
            .join(CLONES_FOLDER)
            .join(base);
        if !is_fresh(&folder) {
            cloned_into(base, &folder)?;
        }
        Ok(Pinned {
            commit: head_commit(&folder)?,
            folder,
        })
    }

    pub(crate) fn source_info(&self) -> io::Result<String> {
        fs::read_to_string(self.folder.join(SOURCE_INFO))
    }

    pub(crate) fn script(&self) -> io::Result<Vec<ScriptFile>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.folder)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !entry.file_type()?.is_file() || entry.metadata()?.len() > MOST_FILE_BYTES {
                continue;
            }
            let Ok(text) = String::from_utf8(fs::read(entry.path())?) else {
                continue;
            };
            if !text.contains('\0') {
                files.push(ScriptFile { name, text });
            }
        }
        files.sort_by(|left, right| {
            file_rank(&left.name)
                .cmp(&file_rank(&right.name))
                .then_with(|| left.name.cmp(&right.name))
        });
        files.truncate(MOST_FILES);
        Ok(files)
    }
}

#[must_use]
pub(crate) fn is_package_name(name: &str) -> bool {
    let allowed =
        |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || NAME_MARKS.contains(&byte);
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    name.len() <= LONGEST_NAME
        && first != b'.'
        && allowed(first)
        && bytes.all(|byte| allowed(byte) || byte == b'-')
}

fn is_fresh(folder: &Path) -> bool {
    fs::metadata(folder.join(GIT_FOLDER))
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|cloned| cloned.elapsed().ok())
        .is_some_and(|age| age < FRESH_FOR)
}

fn cloned_into(base: &str, folder: &Path) -> Result<(), PinError> {
    let keep_failed = |source: io::Error| PinError::Keep {
        base: base.to_string(),
        source,
    };
    let mut part = OsString::from(folder.as_os_str());
    part.push(PART_SUFFIX);
    let part = PathBuf::from(part);
    removed_if_present(&part).map_err(keep_failed)?;
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent).map_err(keep_failed)?;
    }
    let output = Command::new(GIT)
        .args(GIT_SETTINGS)
        .args(["clone", "--depth", "1", "--no-tags", "--quiet", "--"])
        .arg(format!("{AUR_GIT_URL}/{base}.git"))
        .arg(&part)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(PinError::Start)?;
    if !output.status.success() {
        return Err(PinError::Clone {
            base: base.to_string(),
            said: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    removed_if_present(folder).map_err(keep_failed)?;
    fs::rename(&part, folder).map_err(keep_failed)
}

fn removed_if_present(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn head_commit(folder: &Path) -> Result<String, PinError> {
    let output = Command::new(GIT)
        .arg("-C")
        .arg(folder)
        .args(["rev-parse", "--verify", "HEAD"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(PinError::Start)?;
    let commit = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let is_commit = output.status.success()
        && commit.len() == COMMIT_LENGTH
        && commit
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if is_commit {
        Ok(commit)
    } else {
        Err(PinError::BadCommit(commit))
    }
}

fn file_rank(name: &str) -> u8 {
    if name == BUILD_SCRIPT {
        0
    } else if name.ends_with(INSTALL_SCRIPT_SUFFIX) {
        1
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_the_root_helper_accepts_reach_a_path() {
        assert!(is_package_name("localsend-bin"));
        assert!(is_package_name("gtk+3"));
        assert!(!is_package_name("-rf"));
        assert!(!is_package_name("../etc"));
        assert!(!is_package_name(".."));
        assert!(!is_package_name("Upper"));
        assert!(!is_package_name(""));
        assert!(!is_package_name(&"a".repeat(LONGEST_NAME + 1)));
    }
}
