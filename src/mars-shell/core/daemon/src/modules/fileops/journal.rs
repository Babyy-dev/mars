use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::super::files::trash::MountTable;
use super::job::{JobId, JobKind, Problem, ProblemCode, Request, Settled, SourcePrint};
use super::mounts::{self, MountKind};
use super::placing::{self, Placer};
use super::removing;
use super::walking::Folder;
use crate::util::wire_path::StoredPath;
use crate::util::xdg;

const SYNC_EVERY: Duration = Duration::from_secs(2);
const EXTENSION: &str = "jsonl";
const OLDER_EXTENSION: &str = "json";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    kind: String,
    sources: Vec<StoredPath>,
    into: Option<StoredPath>,
    window: Option<String>,
    started: f64,
    partly_landed: Vec<Settled>,
    prints: Vec<SourcePrint>,
    #[serde(skip_serializing)]
    finished: Vec<StoredPath>,
    #[serde(skip_serializing)]
    temp_folders: Vec<StoredPath>,
    #[serde(skip_serializing)]
    replacing: Option<StoredPath>,
    #[serde(skip)]
    unreadable: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    Finished(StoredPath),
    TempFolder(StoredPath),
    Replacing(StoredPath),
    Replaced,
}

pub(super) struct Journal {
    folder: PathBuf,
    path: PathBuf,
    file: fs::File,
    folders: HashSet<PathBuf>,
    synced_folders: HashSet<PathBuf>,
    replacing: bool,
    synced_at: Option<Instant>,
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
            kind: request.kind.to_string(),
            sources: request
                .sources
                .iter()
                .map(|path| path.as_path().into())
                .collect(),
            into: request.into.as_deref().map(StoredPath::from),
            window: request.window.clone(),
            started,
            partly_landed: request.partly_landed.clone(),
            prints: request.prints.clone(),
            ..Record::default()
        };
        let path = path_of(folder, id, request.kind);
        let (mut file, length) = appended_to(&path)?;
        if length == 0 {
            file.write_all(&line_of(&record)?)?;
        }
        Ok(Journal {
            folder: folder.to_path_buf(),
            path,
            file,
            folders: HashSet::new(),
            synced_folders: HashSet::new(),
            replacing: false,
            synced_at: None,
        })
    }

    pub(super) fn finished(&mut self, source: &Path) -> io::Result<()> {
        self.written(&Line::Finished(source.into()))
    }

    pub(super) fn temp_folder(&mut self, folder: &Path) -> io::Result<()> {
        if !self.synced_folders.insert(folder.to_path_buf()) {
            return Ok(());
        }
        if self.folders.insert(folder.to_path_buf()) {
            self.file
                .write_all(&line_of(&Line::TempFolder(folder.into()))?)?;
        }
        self.sync()
    }

    pub(super) fn aside_folder(&mut self, folder: &Path) -> io::Result<()> {
        if !self.folders.insert(folder.to_path_buf()) {
            return Ok(());
        }
        self.written(&Line::TempFolder(folder.into()))
    }

    pub(super) fn replacing(&mut self, target: &Path) -> io::Result<()> {
        self.file
            .write_all(&line_of(&Line::Replacing(target.into()))?)?;
        self.replacing = true;
        self.sync()
    }

    pub(super) fn replaced(&mut self) -> io::Result<()> {
        if !std::mem::take(&mut self.replacing) {
            return Ok(());
        }
        self.written(&Line::Replaced)
    }

    pub(super) fn end(self) -> io::Result<()> {
        fs::remove_file(&self.path)
    }

    fn written(&mut self, line: &Line) -> io::Result<()> {
        self.file.write_all(&line_of(line)?)?;
        if self
            .synced_at
            .is_some_and(|synced| synced.elapsed() >= SYNC_EVERY)
        {
            self.sync()?;
        }
        Ok(())
    }

    fn sync(&mut self) -> io::Result<()> {
        self.file.sync_data()?;
        if self.synced_at.is_none() {
            fs::File::open(&self.folder)?.sync_all()?;
        }
        self.synced_at = Some(Instant::now());
        Ok(())
    }
}

fn path_of(folder: &Path, id: JobId, kind: JobKind) -> PathBuf {
    folder.join(format!("{id}.{kind}.{EXTENSION}"))
}

fn appended_to(path: &Path) -> io::Result<(fs::File, u64)> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(path)?;
    let length = file.metadata()?.len();
    if length > 0 && !ends_a_line(&file, length)? {
        file.write_all(b"\n")?;
    }
    Ok((file, length))
}

fn ends_a_line(file: &fs::File, length: u64) -> io::Result<bool> {
    let mut last = [0];
    file.read_exact_at(&mut last, length - 1)?;
    Ok(last == *b"\n")
}

#[must_use]
pub(super) fn earlier_run_swept(folder: &Path, id: JobId, kind: JobKind) -> Vec<Problem> {
    let path = path_of(folder, id, kind);
    if !path.exists() {
        return Vec::new();
    }
    let record = recorded(&path, &kind.to_string());
    let mut folders: Vec<PathBuf> = record.temp_folders.into_iter().map(PathBuf::from).collect();
    folders.extend(record.into.map(PathBuf::from));
    let mut problems = parts_removed(&folders, id.0);
    if let Some(target) = record.replacing.map(PathBuf::from) {
        let table = MountTable::read();
        if replace_settled(&table, &target) {
            let _named_again_if_unwritten = replace_dropped(&path);
        }
        problems.extend(replace_cut_off(&table, target));
    }
    problems
}

fn replace_settled(table: &MountTable, target: &Path) -> bool {
    mounts::stallable_top_in(table, target).is_none()
        && fs::symlink_metadata(target)
            .map_or_else(|error| error.kind() == io::ErrorKind::NotFound, |_| true)
}

fn replace_dropped(journal: &Path) -> io::Result<()> {
    let (mut file, _) = appended_to(journal)?;
    file.write_all(&line_of(&Line::Replaced)?)
}

fn line_of(value: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    Ok(line)
}

#[derive(Debug)]
pub(super) struct CutOff {
    pub id: JobId,
    pub kind: String,
    pub sources: Vec<PathBuf>,
    pub into: Option<PathBuf>,
    pub window: Option<String>,
    pub started: f64,
    pub finished: HashSet<PathBuf>,
    pub partly_landed: Vec<Settled>,
    pub prints: Vec<SourcePrint>,
    pub problems: Vec<Problem>,
    pub parts_on_mounts: Vec<PathBuf>,
    pub journal: PathBuf,
}

#[must_use]
pub(super) fn cut_off_jobs(folder: &Path) -> Vec<CutOff> {
    let Ok(found) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let table = MountTable::read();
    let mut cut = Vec::new();
    for entry in found.flatten() {
        let file = entry.path();
        let Some((id, kind)) = job_of(&file) else {
            fs::remove_file(&file).ok();
            continue;
        };
        let job = cleaned_up(id, recorded(&file, kind), &table, file);
        if job.parts_on_mounts.is_empty() {
            fs::remove_file(&job.journal).ok();
        }
        cut.push(job);
    }
    cut.sort_by_key(|cut| cut.id);
    cut
}

fn job_of(file: &Path) -> Option<(JobId, &str)> {
    let extension = file.extension()?;
    if extension != EXTENSION && extension != OLDER_EXTENSION {
        return None;
    }
    let stem = file.file_stem()?.to_str()?;
    let (id, kind) = stem.split_once('.').unwrap_or((stem, ""));
    Some((id.parse().ok()?, kind))
}

fn recorded(file: &Path, kind_in_name: &str) -> Record {
    let text = fs::read(file).unwrap_or_default();
    let mut lines = text.split(|byte| *byte == b'\n');
    let mut record = lines
        .next()
        .and_then(|first| serde_json::from_slice(first).ok())
        .unwrap_or_else(|| Record {
            kind: kind_in_name.to_string(),
            started: modified_s(file),
            unreadable: true,
            ..Record::default()
        });
    for line in lines.filter_map(|line| serde_json::from_slice(line).ok()) {
        match line {
            Line::Finished(source) => record.finished.push(source),
            Line::TempFolder(folder) => record.temp_folders.push(folder),
            Line::Replacing(target) => record.replacing = Some(target),
            Line::Replaced => record.replacing = None,
        }
    }
    record
}

fn modified_s(file: &Path) -> f64 {
    fs::metadata(file)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |since| since.as_secs_f64())
}

fn cleaned_up(id: JobId, record: Record, table: &MountTable, journal: PathBuf) -> CutOff {
    let sources: Vec<PathBuf> = record.sources.into_iter().map(PathBuf::from).collect();
    let finished: HashSet<PathBuf> = record.finished.into_iter().map(PathBuf::from).collect();
    let into = record.into.map(PathBuf::from);
    let mut folders: Vec<PathBuf> = record.temp_folders.into_iter().map(PathBuf::from).collect();
    folders.extend(into.clone());
    let (parts_on_mounts, folders): (Vec<PathBuf>, Vec<PathBuf>) = folders
        .into_iter()
        .partition(|folder| mounts::stallable_top_in(table, folder).is_some());
    let mut problems = parts_removed(&folders, id.0);
    if record.unreadable {
        problems.push(Problem {
            path: journal.clone(),
            code: ProblemCode::CutOff,
            msg: "Its own record was cut off too, so what else it had done is unknown".into(),
        });
    }
    problems.extend(
        sources
            .iter()
            .filter(|source| !finished.contains(*source))
            .map(|source| Problem {
                path: source.clone(),
                code: ProblemCode::CutOff,
                msg: "It was cut off when the shell stopped".into(),
            }),
    );
    problems.extend(
        record
            .replacing
            .map(PathBuf::from)
            .and_then(|target| replace_cut_off(table, target)),
    );
    CutOff {
        id,
        kind: record.kind,
        sources,
        into,
        window: record.window,
        started: record.started,
        finished,
        partly_landed: record.partly_landed,
        prints: record.prints,
        problems,
        parts_on_mounts,
        journal,
    }
}

#[must_use]
pub(super) fn parts_removed(folders: &[PathBuf], job: u64) -> Vec<Problem> {
    folders
        .iter()
        .flat_map(|folder| swept(folder, JobId(job)))
        .collect()
}

fn swept(folder: &Path, job: JobId) -> Vec<Problem> {
    let opened = match Folder::open(folder) {
        Ok(opened) => opened,
        Err(rustix::io::Errno::NOENT) => return Vec::new(),
        Err(_) => return vec![unremoved(folder)],
    };
    let Ok(names) = opened.names() else {
        return vec![unremoved(folder)];
    };
    let placer = Placer::new(job, MountKind::of(folder));
    let mut problems = Vec::new();
    let mut removed = true;
    for name in names {
        if let Some(target) = placer.aside_of(&name) {
            problems.extend(set_aside_again(&placer, &opened, &name, target));
        } else if placer.temp_of(&name).is_some() {
            removed &= removing::remove_tree(&opened, &name, None).is_ok();
        }
    }
    if !removed {
        problems.push(unremoved(folder));
    }
    problems
}

fn set_aside_again(
    placer: &Placer,
    folder: &Folder,
    aside: &OsStr,
    target: &OsStr,
) -> Option<Problem> {
    let stopped = "The shell stopped while it was moving or replacing this";
    let (code, msg) = match placer.renamed(folder, aside, folder, target) {
        Ok(()) if !placing::may_be_cut(aside) => return None,
        Ok(()) => (
            ProblemCode::CutOff,
            format!(
                "{stopped}; its name may have been shortened; it is back as {}",
                target.to_string_lossy()
            ),
        ),
        Err(_) => match placer.kept_both(folder, aside, folder, target) {
            Ok(kept) => (
                ProblemCode::KeptBoth,
                format!(
                    "{stopped}; kept both, the other as {}",
                    kept.to_string_lossy()
                ),
            ),
            Err(error) => (
                ProblemCode::Failed,
                format!(
                    "{stopped}; the other file is left at {} ({error})",
                    folder.path_of(aside).display()
                ),
            ),
        },
    };
    Some(Problem {
        path: folder.path_of(target),
        code,
        msg,
    })
}

fn replace_cut_off(table: &MountTable, target: PathBuf) -> Option<Problem> {
    let msg = if mounts::stallable_top_in(table, &target).is_some() {
        "The shell stopped while it was replacing this; if it is missing, the old one is in the Trash"
    } else if fs::symlink_metadata(&target)
        .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    {
        "The shell stopped while it was replacing this; the old one is in the Trash"
    } else {
        return None;
    };
    Some(Problem {
        path: target,
        code: ProblemCode::CutOff,
        msg: msg.into(),
    })
}

fn unremoved(folder: &Path) -> Problem {
    Problem {
        path: folder.to_path_buf(),
        code: ProblemCode::Failed,
        msg: "Unfinished pieces here couldn't be removed".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::fileops::job::JobKind;
    use crate::modules::fileops::tests::{Scratch, work};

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
            partly_landed: Vec::new(),
            prints: Vec::new(),
            renaming: None,
        };
        let mut journal = Journal::begin(&journals, JobId(7), &request, 1.0).unwrap();
        journal.temp_folder(&merged).unwrap();
        journal.finished(&from.join("a")).unwrap();

        let cut = cut_off_jobs(&journals);

        assert_eq!(cut.len(), 1);
        assert_eq!(cut[0].id, JobId(7));
        let codes: Vec<_> = cut[0]
            .problems
            .iter()
            .map(|problem| (problem.code, problem.path.clone()))
            .collect();
        assert_eq!(codes, vec![(ProblemCode::CutOff, from.join("b"))]);
        assert!(!into.join(".b.mars-part-7").exists());
        assert!(!merged.join(".x.jpg.mars-part-7").exists());
        assert!(merged.join(".y.jpg.mars-part-8").exists());
        assert!(into.join("a").exists());
        assert!(cut_off_jobs(&journals).is_empty());
        fs::remove_dir_all(&root).ok();
    }

    fn pieces_of_7_and_8(folder: &Path) {
        fs::write(folder.join(".x.jpg.mars-part-7"), "half").unwrap();
        fs::write(folder.join(".y.jpg.mars-part-8"), "other job").unwrap();
    }

    fn only_job_8s_piece_is_left(folder: &Path) {
        assert!(!folder.join(".x.jpg.mars-part-7").exists());
        assert!(folder.join(".y.jpg.mars-part-8").exists());
    }

    #[test]
    fn a_journal_from_an_older_build_with_fields_missing_still_has_its_pieces_removed() {
        let scratch = Scratch::new("journal-older");
        let journals = scratch.dir("journal");
        let merged = scratch.dir("into/Photos");
        pieces_of_7_and_8(&merged);
        let older = serde_json::json!({"job": 7, "kind": "copy", "temp_folders": [merged]});
        fs::write(journals.join("7.json"), older.to_string()).unwrap();

        let cut = cut_off_jobs(&journals);

        assert_eq!(cut.len(), 1);
        assert_eq!((cut[0].id, cut[0].kind.as_str()), (JobId(7), "copy"));
        only_job_8s_piece_is_left(&merged);
        assert!(!journals.join("7.json").exists());
    }

    #[test]
    fn an_unreadable_journal_keeps_its_id_and_kind_says_it_was_cut_and_is_still_swept() {
        let scratch = Scratch::new("journal-torn");
        let journals = scratch.dir("journal");
        let merged = scratch.dir("into/Photos");
        pieces_of_7_and_8(&merged);
        let folder_line = serde_json::json!({"temp_folder": merged});
        let torn = format!("{{\"kind\": \"co\n{folder_line}\n{{\"finis");
        let journal = journals.join("7.copy.jsonl");
        fs::write(&journal, torn).unwrap();
        let written = modified_s(&journal);

        let cut = cut_off_jobs(&journals);

        assert_eq!(cut.len(), 1);
        assert_eq!((cut[0].id, cut[0].kind.as_str()), (JobId(7), "copy"));
        assert!(written > 0.0);
        assert!(
            (cut[0].started - written).abs() < 1e-3,
            "{}",
            cut[0].started
        );
        let problems: Vec<_> = cut[0]
            .problems
            .iter()
            .map(|problem| (problem.code, &problem.path))
            .collect();
        assert_eq!(problems, [(ProblemCode::CutOff, &journal)]);
        only_job_8s_piece_is_left(&merged);
        assert!(!journal.exists());
    }

    #[test]
    fn a_journal_from_an_older_build_with_paths_as_byte_arrays_still_sweeps_its_into() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let scratch = Scratch::new("journal-bytes");
        let journals = scratch.dir("journal");
        let mut into_bytes = scratch.0.as_os_str().as_bytes().to_vec();
        into_bytes.extend_from_slice(b"/d\xe9j\xe0");
        let into = PathBuf::from(std::ffi::OsString::from_vec(into_bytes.clone()));
        fs::create_dir(&into).unwrap();
        pieces_of_7_and_8(&into);
        let source = [into_bytes.as_slice(), b"/../caf\xe9"].concat();
        let older = serde_json::json!({"kind": "copy", "sources": [source], "into": into_bytes, "started": 1.0});
        fs::write(journals.join("7.copy.jsonl"), format!("{older}\n")).unwrap();

        let cut = cut_off_jobs(&journals);

        assert_eq!(cut.len(), 1);
        let problems: Vec<_> = cut[0]
            .problems
            .iter()
            .map(|problem| (problem.code, problem.path.as_os_str().as_bytes()))
            .collect();
        assert_eq!(problems, [(ProblemCode::CutOff, source.as_slice())]);
        only_job_8s_piece_is_left(&into);
    }

    fn copy_into(into: PathBuf) -> Request {
        Request {
            kind: JobKind::Copy,
            sources: Vec::new(),
            into: Some(into),
            window: None,
            on_clash: None,
            retrying: false,
            trashed: Vec::new(),
            permissions: None,
            edits: Vec::new(),
            partly_landed: Vec::new(),
            prints: Vec::new(),
            renaming: None,
        }
    }

    #[test]
    fn a_folder_is_on_disk_in_the_journal_before_a_piece_goes_in_it() {
        let scratch = Scratch::new("journal-synced");
        let journals = scratch.dir("journal");
        let request = copy_into(scratch.join("into"));
        let mut journal = Journal::begin(&journals, JobId(7), &request, 1.0).unwrap();
        assert!(journal.synced_at.is_none());

        journal.temp_folder(&scratch.join("into/Photos")).unwrap();

        assert!(journal.synced_at.is_some());
    }

    #[test]
    fn a_new_folder_adds_one_line_and_a_known_one_writes_nothing() {
        let scratch = Scratch::new("journal-lines");
        let journals = scratch.dir("journal");
        let request = copy_into(scratch.join("into"));
        let mut journal = Journal::begin(&journals, JobId(7), &request, 1.0).unwrap();
        for _ in 0..3 {
            for name in ["a", "b"] {
                journal.temp_folder(&scratch.join(name)).unwrap();
            }
        }

        let journal = journals.join("7.copy.jsonl");
        let text = fs::read_to_string(&journal).unwrap();
        assert_eq!(text.lines().count(), 3);
        let folders = recorded(&journal, "copy").temp_folders;
        assert_eq!(folders.len(), 2);
    }

    #[test]
    fn a_retry_sweeps_what_its_first_run_left_and_a_later_cut_still_finds_those_folders() {
        let scratch = Scratch::new("journal-retry");
        let journals = scratch.dir("journal");
        let merged = scratch.dir("into/Photos");
        let request = copy_into(scratch.join("into"));
        let ran = |merged: Option<&Path>| {
            let (work, _noted, _owner) = work(request.clone(), None);
            let work = work.for_job(Some((journals.clone(), 1.0)), None);
            work.begin_journal();
            if let Some(merged) = merged {
                work.journal_temp_folder(merged);
            }
        };
        ran(Some(&merged));
        fs::write(merged.join(".x.jpg.mars-part-1"), "first run's half").unwrap();
        fs::write(merged.join(".y.jpg.mars-part-8"), "other job").unwrap();

        ran(None);

        assert!(!merged.join(".x.jpg.mars-part-1").exists());
        fs::write(merged.join(".z.jpg.mars-part-1"), "retry's half").unwrap();
        let cut = cut_off_jobs(&journals);
        assert_eq!(cut.len(), 1);
        assert!(!merged.join(".z.jpg.mars-part-1").exists());
        assert!(merged.join(".y.jpg.mars-part-8").exists());
    }

    #[test]
    fn a_folder_first_set_aside_in_is_still_synced_before_a_temp_name_goes_in_it() {
        let scratch = Scratch::new("journal-aside-then-temp");
        let journals = scratch.dir("journal");
        let request = copy_into(scratch.join("into"));
        let mut journal = Journal::begin(&journals, JobId(7), &request, 1.0).unwrap();
        let folder = scratch.join("into/Photos");
        journal.aside_folder(&folder).unwrap();
        assert!(journal.synced_at.is_none());

        journal.temp_folder(&folder).unwrap();

        assert!(journal.synced_at.is_some());
        let text = fs::read_to_string(journals.join("7.copy.jsonl")).unwrap();
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn a_file_set_aside_under_a_cut_name_comes_back_with_a_row_naming_where_it_went() {
        let scratch = Scratch::new("journal-aside-cut");
        let journals = scratch.dir("journal");
        let from = scratch.dir("from");
        let name = format!("{}.txt", "é".repeat(124));
        let placer = Placer::new(JobId(7), MountKind::of(&from));
        let aside = placer.aside_name(OsStr::new(&name));
        fs::write(from.join(&aside), "mine").unwrap();
        let moved = copy_into(scratch.join("into"));
        let mut journal = Journal::begin(&journals, JobId(7), &moved, 1.0).unwrap();
        journal.aside_folder(&from).unwrap();

        let cut = cut_off_jobs(&journals);

        let came_back = placer.aside_of(&aside).unwrap();
        assert!(came_back.len() < name.len());
        assert_eq!(fs::read_to_string(from.join(came_back)).unwrap(), "mine");
        let problems: Vec<_> = cut[0]
            .problems
            .iter()
            .map(|problem| (problem.code, problem.path.clone()))
            .collect();
        assert_eq!(problems, [(ProblemCode::CutOff, from.join(came_back))]);
    }

    #[test]
    fn a_retry_after_a_torn_last_line_starts_its_lines_on_a_new_line() {
        let scratch = Scratch::new("journal-torn-tail");
        let journals = scratch.dir("journal");
        let request = copy_into(scratch.join("into"));
        let mut journal = Journal::begin(&journals, JobId(7), &request, 1.0).unwrap();
        journal.temp_folder(&scratch.join("a")).unwrap();
        journal.file.write_all(br#"{"temp_folder":"/ha"#).unwrap();
        drop(journal);

        let mut journal = Journal::begin(&journals, JobId(7), &request, 2.0).unwrap();
        journal.temp_folder(&scratch.join("b")).unwrap();

        let folders: Vec<PathBuf> = recorded(&journals.join("7.copy.jsonl"), "copy")
            .temp_folders
            .into_iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(folders, [scratch.join("a"), scratch.join("b")]);
    }

    #[test]
    fn a_replace_the_retry_named_is_not_named_again_by_a_later_cut() {
        let scratch = Scratch::new("journal-retry-replace");
        let journals = scratch.dir("journal");
        let into = scratch.dir("into");
        let request = copy_into(into.clone());
        let mut journal = Journal::begin(&journals, JobId(7), &request, 1.0).unwrap();
        journal.replacing(&into.join("a.txt")).unwrap();
        drop(journal);

        let at_retry = earlier_run_swept(&journals, JobId(7), JobKind::Copy);
        Journal::begin(&journals, JobId(7), &request, 2.0).unwrap();
        let cut = cut_off_jobs(&journals);

        let codes: Vec<_> = at_retry.iter().map(|problem| problem.code).collect();
        assert_eq!(codes, [ProblemCode::CutOff]);
        assert!(cut[0].problems.is_empty(), "{:?}", cut[0].problems);
    }
}
