use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use thiserror::Error;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

const BSDTAR: &str = "bsdtar";
const ONE_TOP_FOLDER: &str = "1";

#[derive(Debug, Error)]
pub(super) enum UnpackError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{BSDTAR} {}: {said}", archive.display())]
    Refused { archive: PathBuf, said: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    AsListed,
    UnderOneTopFolder,
}

#[must_use]
pub(super) fn top_folders<'path>(paths: impl Iterator<Item = &'path str>) -> Vec<String> {
    let tops: BTreeSet<&str> = paths
        .filter_map(|path| {
            path.split('/')
                .find(|part| !part.is_empty() && *part != ".")
        })
        .collect();
    tops.into_iter().map(String::from).collect()
}

pub(super) async fn unpacked(
    archive: &Path,
    into: &Path,
    folders: &[String],
    layout: Layout,
) -> Result<(), UnpackError> {
    tokio::fs::create_dir_all(into)
        .await
        .map_err(|source| UnpackError::Io {
            path: into.to_path_buf(),
            source,
        })?;
    let mut bsdtar = Command::new(BSDTAR);
    bsdtar.arg("-xmf").arg(archive).arg("-C").arg(into);
    let patterns: Vec<String> = match layout {
        Layout::AsListed => folders.to_vec(),
        Layout::UnderOneTopFolder => {
            let top = top_folder(archive).await?;
            bsdtar.args(["--strip-components", ONE_TOP_FOLDER]);
            folders
                .iter()
                .map(|folder| format!("{top}/{folder}"))
                .collect()
        }
    };
    let output = bsdtar
        .args(patterns)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|source| UnpackError::Io {
            path: PathBuf::from(BSDTAR),
            source,
        })?;
    if output.status.success() {
        return Ok(());
    }
    Err(UnpackError::Refused {
        archive: archive.to_path_buf(),
        said: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}

async fn top_folder(archive: &Path) -> Result<String, UnpackError> {
    let refused = |said: &str| UnpackError::Refused {
        archive: archive.to_path_buf(),
        said: said.to_string(),
    };
    let mut listing = Command::new(BSDTAR)
        .arg("-tf")
        .arg(archive)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|source| UnpackError::Io {
            path: PathBuf::from(BSDTAR),
            source,
        })?;
    let names = listing
        .stdout
        .take()
        .expect("the listing's stdout is piped");
    let first = BufReader::new(names)
        .lines()
        .next_line()
        .await
        .map_err(|source| UnpackError::Io {
            path: archive.to_path_buf(),
            source,
        })?
        .ok_or_else(|| refused("an empty archive"))?;
    top_folders(std::iter::once(first.as_str()))
        .into_iter()
        .next()
        .ok_or_else(|| refused("no top folder"))
}
