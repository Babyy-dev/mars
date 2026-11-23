use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::mime::{Kind, MimeDb};
use super::unlocked::Identity;
use crate::util::helper::{path_from_wire, wire_path};
use crate::util::helper_child::Request;

const SINGLE_STREAMS: &[&str] = &[
    "application/gzip",
    "application/x-bzip2",
    "application/x-xz",
    "application/zstd",
    "application/x-lzma",
    "application/x-compress",
    "application/x-lz4",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inside {
    pub archive: PathBuf,
    pub inner: String,
}

#[must_use]
pub(crate) fn is_browsable(mime: &MimeDb, name: &str) -> bool {
    is_browsable_type(mime, mime.by_name(name))
}

#[must_use]
pub(crate) fn is_browsable_type(mime: &MimeDb, found: &str) -> bool {
    mime.kind(found) == Kind::Archive && !SINGLE_STREAMS.contains(&mime.canonical(found))
}

#[must_use]
pub(crate) fn split(path: &Path, mime: &MimeDb) -> Option<Inside> {
    let mut archive = PathBuf::from("/");
    let mut parts = path.strip_prefix("/").ok()?.components();
    for part in parts.by_ref() {
        archive.push(part);
        let stat = rustix::fs::lstat(&archive).ok()?;
        if rustix::fs::FileType::from_raw_mode(stat.st_mode) == rustix::fs::FileType::Directory {
            continue;
        }
        let name = part.as_os_str().to_str()?;
        if !rustix::fs::FileType::from_raw_mode(stat.st_mode).is_file() || !is_browsable(mime, name)
        {
            return None;
        }
        let inner = parts.as_path().to_str()?.trim_end_matches('/').to_string();
        return Some(Inside { archive, inner });
    }
    None
}

pub(crate) fn split_in_child(request: Request) {
    let Some(paths) = request.args["paths"].as_array() else {
        return request.fail("bad_request", "paths: a list of paths");
    };
    let mime = MimeDb::load();
    let found: Vec<Value> = paths
        .iter()
        .map(|path| {
            let inside = path_from_wire(path).and_then(|path| split(&path, &mime))?;
            let identity = Identity::of_file(&inside.archive).ok();
            Some(json!({
                "archive": wire_path(&inside.archive),
                "inner": inside.inner,
                "identity": identity,
            }))
        })
        .map(|found| found.unwrap_or(Value::Null))
        .collect();
    request.done(json!({ "found": found }));
}

#[must_use]
pub(crate) fn split_from_wire(wire: &Value) -> Option<(Inside, Option<Identity>)> {
    let inside = Inside {
        archive: path_from_wire(&wire["archive"])?,
        inner: wire["inner"].as_str()?.to_string(),
    };
    Some((
        inside,
        serde_json::from_value(wire["identity"].clone()).ok(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system_types() -> MimeDb {
        MimeDb::from_folders(vec![PathBuf::from("/usr/share/mime")])
    }

    #[test]
    fn the_archive_is_the_first_regular_file_on_the_path() {
        let folder = tempfile_folder();
        std::fs::write(folder.join("a.zip"), b"PK").unwrap();
        std::fs::write(folder.join("notes.txt"), b"x").unwrap();
        std::fs::write(folder.join("one.gz"), b"x").unwrap();
        let mime = system_types();
        assert_eq!(
            split(&folder.join("a.zip/dir/x.txt"), &mime),
            Some(Inside {
                archive: folder.join("a.zip"),
                inner: "dir/x.txt".into()
            })
        );
        assert_eq!(
            split(&folder.join("a.zip"), &mime).map(|inside| inside.inner),
            Some(String::new())
        );
        assert_eq!(split(&folder.join("notes.txt/x"), &mime), None);
        assert_eq!(split(&folder.join("one.gz/x"), &mime), None);
        assert_eq!(split(&folder, &mime), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn tempfile_folder() -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mars-archive-path-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }
}
