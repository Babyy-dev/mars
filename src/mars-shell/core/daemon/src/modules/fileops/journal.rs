use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::job::{ItemError, JobId, Problem, Request};
use super::mounts;
use super::removing;
use super::walking::Folder;
use crate::util::arrivals::PART_MARK;
use crate::util::xdg;

const WRITE_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum StoredPath {
    Text(String),
    Bytes(Vec<u8>),
}

impl From<&Path> for StoredPath {
    fn from(path: &Path) -> StoredPath {
        match path.to_str() {
            Some(text) => StoredPath::Text(text.to_string()),
            None => StoredPath::Bytes(path.as_os_str().as_bytes().to_vec()),
        }
    }
}

impl From<StoredPath> for PathBuf {
    fn from(stored: StoredPath) -> PathBuf {
        match stored {
            StoredPath::Text(text) => PathBuf::from(text),
            StoredPath::Bytes(bytes) => PathBuf::from(OsString::from_vec(bytes)),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Record {
    pub job: u64,
    pub kind: String,
    sources: Vec<StoredPath>,
    into: Option<StoredPath>,
    window: Option<String>,
    started: f64,
    finished: Vec<StoredPath>,
    temp_folders: Vec<StoredPath>,
}

pub(super) struct Journal {
    file: PathBuf,
    record: Record,
    written_at: Instant,
}

#[must_use]
pub(super) fn folder() -> PathBuf {
    xdg::state().join("mars/fileops")
}

impl Journal {
    pub(super) fn begin(
        folder: &Path,
        id: JobId,
        request: &Request,
        started: f64,
    ) -> io::Result<Journal> {
        fs::create_dir_all(folder)?;
        let record = Record {
            job: id.0,
            kind: request.kind.as_str().to_string(),
            sources: request
                .sources
                .iter()
                .map(|path| path.as_path().into())
                .collect(),
            into: request.into.as_deref().map(StoredPath::from),
            window: request.window.clone(),
            started,
            finished: Vec::new(),
            temp_folders: Vec::new(),
        };
        let mut journal = Journal {
            file: folder.join(format!("{id}.json")),
            record,
            written_at: Instant::now(),
        };
        journal.write()?;
        Ok(journal)
    }

    pub(super) fn finished(&mut self, source: &Path) -> io::Result<()> {
        self.record.finished.push(source.into());
        if self.written_at.elapsed() < WRITE_EVERY {
            return Ok(());
        }
        self.write()
    }

    pub(super) fn temp_folder(&mut self, folder: &Path) -> io::Result<()> {
        let stored = StoredPath::from(folder);
        if self.record.temp_folders.contains(&stored) {
            return Ok(());
        }
        self.record.temp_folders.push(stored);
        self.write()
    }

    pub(super) fn end(self) -> io::Result<()> {
        fs::remove_file(&self.file)
    }

    fn write(&mut self) -> io::Result<()> {
        let text = serde_json::to_vec(&self.record)?;
        let temp = self.file.with_extension("json.new");
        fs::write(&temp, text)?;
        fs::rename(&temp, &self.file)?;
        self.written_at = Instant::now();
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn written(&mut self) -> io::Result<()> {
        self.write()
    }
}

#[derive(Debug)]
pub(super) struct CutOff {
    pub id: JobId,
    pub kind: String,
    pub sources: Vec<PathBuf>,
    pub into: Option<PathBuf>,
    pub window: Option<String>,
    pub started: f64,
    pub problems: Vec<Problem>,
    pub parts_on_mounts: Vec<PathBuf>,
}

#[must_use]
pub(super) fn cut_off_jobs(folder: &Path) -> Vec<CutOff> {
    let Ok(found) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut cut = Vec::new();
    for entry in found.flatten() {
        let file = entry.path();
        if file.extension().is_none_or(|extension| extension != "json") {
            fs::remove_file(&file).ok();
            continue;
        }
        let read = fs::read(&file).ok();
        fs::remove_file(&file).ok();
        if let Some(record) = read.and_then(|text| serde_json::from_slice(&text).ok()) {
            cut.push(cleaned_up(record));
        }
    }
    cut.sort_by_key(|cut| cut.id);
    cut
}

fn cleaned_up(record: Record) -> CutOff {
    let sources: Vec<PathBuf> = record.sources.into_iter().map(PathBuf::from).collect();
    let finished: Vec<PathBuf> = record.finished.into_iter().map(PathBuf::from).collect();
    let into = record.into.map(PathBuf::from);
    let mut folders: Vec<PathBuf> = record.temp_folders.into_iter().map(PathBuf::from).collect();
    folders.extend(into.clone());
    let (parts_on_mounts, folders): (Vec<PathBuf>, Vec<PathBuf>) = folders
        .into_iter()
        .partition(|folder| mounts::stallable_top(folder).is_some());
    let mut problems = parts_removed(&folders, record.job);
    problems.extend(
        sources
            .iter()
            .filter(|source| !finished.contains(source))
            .map(|source| Problem {
                path: source.clone(),
                code: "cut_off",
                msg: "It was cut off when the shell stopped".into(),
            }),
    );
    CutOff {
        id: JobId(record.job),
        kind: record.kind,
        sources,
        into,
        window: record.window,
        started: record.started,
        problems,
        parts_on_mounts,
    }
}

#[must_use]
pub(super) fn parts_removed(folders: &[PathBuf], job: u64) -> Vec<Problem> {
    folders
        .iter()
        .filter(|folder| remove_parts(folder, job).is_err())
        .map(|folder| Problem {
            path: folder.clone(),
            code: "failed",
            msg: "Unfinished pieces here couldn't be removed".into(),
        })
        .collect()
}

fn remove_parts(folder: &Path, job: u64) -> Result<(), ItemError> {
    let opened = match Folder::open(folder) {
        Ok(opened) => opened,
        Err(rustix::io::Errno::NOENT) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let suffix = format!("{PART_MARK}{job}");
    for name in opened.names()? {
        let bytes = name.as_bytes();
        if bytes.starts_with(b".") && bytes.ends_with(suffix.as_bytes()) {
            removing::remove_tree(&opened, &name, None)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::fileops::job::JobKind;

    #[test]
    fn a_dead_jobs_pieces_go_and_what_was_cut_off_is_named() {
        let root = std::env::temp_dir().join(format!("mars-journal-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let journals = root.join("journal");
        let from = root.join("from");
        let into = root.join("into");
        let merged = into.join("Photos");
        for folder in [&from, &merged] {
            fs::create_dir_all(folder).unwrap();
        }
        for name in ["a", "b"] {
            fs::write(from.join(name), name).unwrap();
        }
        fs::write(into.join("a"), "a").unwrap();
        fs::create_dir_all(into.join(".b.mars-part-7/inside")).unwrap();
        fs::write(merged.join(".x.jpg.mars-part-7"), "half").unwrap();
        fs::write(merged.join(".y.jpg.mars-part-8"), "other job").unwrap();
        let request = Request {
            kind: JobKind::Copy,
            sources: vec![from.join("a"), from.join("b")],
            into: Some(into.clone()),
            window: None,
            on_clash: None,
            retrying: false,
            trashed: Vec::new(),
            permissions: None,
            edits: Vec::new(),
        };
        let mut journal = Journal::begin(&journals, JobId(7), &request, 1.0).unwrap();
        journal.temp_folder(&merged).unwrap();
        journal.finished(&from.join("a")).unwrap();
        journal.written().unwrap();

        let cut = cut_off_jobs(&journals);

        assert_eq!(cut.len(), 1);
        assert_eq!(cut[0].id, JobId(7));
        let codes: Vec<_> = cut[0]
            .problems
            .iter()
            .map(|problem| (problem.code, problem.path.clone()))
            .collect();
        assert_eq!(codes, vec![("cut_off", from.join("b"))]);
        assert!(!into.join(".b.mars-part-7").exists());
        assert!(!merged.join(".x.jpg.mars-part-7").exists());
        assert!(merged.join(".y.jpg.mars-part-8").exists());
        assert!(into.join("a").exists());
        assert!(cut_off_jobs(&journals).is_empty());
        fs::remove_dir_all(&root).ok();
    }
}
