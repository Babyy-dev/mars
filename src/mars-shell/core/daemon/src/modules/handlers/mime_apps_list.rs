use std::fs;
use std::io;
use std::io::{ErrorKind, Write};
use std::iter;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const NEW_LIST_MODE: u32 = 0o644;
const PERMISSION_BITS: u32 = 0o7777;
const TEMPORARY_SUFFIX_LENGTH: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Defaults,
    Added,
    Removed,
}

impl Group {
    fn header(self) -> &'static str {
        match self {
            Group::Defaults => "[Default Applications]",
            Group::Added => "[Added Associations]",
            Group::Removed => "[Removed Associations]",
        }
    }

    fn of_header(line: &str) -> Option<Group> {
        [Group::Defaults, Group::Added, Group::Removed]
            .into_iter()
            .find(|group| group.header() == line)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct MimeAppsList {
    lines: Vec<String>,
}

struct KeyLine<'list> {
    group: Group,
    at: usize,
    key: &'list str,
    value: &'list str,
}

impl MimeAppsList {
    #[must_use]
    pub(super) fn parse(text: &str) -> MimeAppsList {
        MimeAppsList {
            lines: text.lines().map(String::from).collect(),
        }
    }

    pub(super) fn read(path: &Path) -> io::Result<Option<MimeAppsList>> {
        match fs::read_to_string(path) {
            Ok(text) => Ok(Some(MimeAppsList::parse(&text))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    #[must_use]
    pub(super) fn text(&self) -> String {
        let mut text = self.lines.join("\n");
        text.push('\n');
        text
    }

    #[must_use]
    pub(super) fn ids(&self, group: Group, is_wanted_type: impl Fn(&str) -> bool) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        for line in self.key_lines() {
            if line.group != group || !is_wanted_type(line.key) {
                continue;
            }
            for id in line.value.split(';').map(str::trim) {
                if !id.is_empty() && !ids.iter().any(|known| known == id) {
                    ids.push(id.to_string());
                }
            }
        }
        ids
    }

    #[must_use]
    pub(super) fn has(&self, group: Group, mime: &str) -> bool {
        self.key_lines()
            .any(|line| line.group == group && line.key == mime)
    }

    pub(super) fn set(&mut self, group: Group, mime: &str, ids: &[String]) {
        let existing = self
            .key_lines()
            .find(|line| line.group == group && line.key == mime)
            .map(|line| line.at);
        let line = format!("{mime}={};", ids.join(";"));
        match (existing, ids.is_empty()) {
            (Some(at), true) => {
                self.lines.remove(at);
            }
            (Some(at), false) => self.lines[at] = line,
            (None, true) => {}
            (None, false) => self.insert_into(group, line),
        }
    }

    fn insert_into(&mut self, group: Group, line: String) {
        let Some(header_at) = self
            .lines
            .iter()
            .position(|known| known.trim() == group.header())
        else {
            if self
                .lines
                .last()
                .is_some_and(|last| !last.trim().is_empty())
            {
                self.lines.push(String::new());
            }
            self.lines.push(group.header().to_string());
            self.lines.push(line);
            return;
        };
        let group_end = self.lines[header_at + 1..]
            .iter()
            .position(|known| known.trim_start().starts_with('['))
            .map_or(self.lines.len(), |offset| header_at + 1 + offset);
        let mut insert_at = group_end;
        while insert_at > header_at + 1 && self.lines[insert_at - 1].trim().is_empty() {
            insert_at -= 1;
        }
        self.lines.insert(insert_at, line);
    }

    fn key_lines(&self) -> impl Iterator<Item = KeyLine<'_>> {
        let mut group = None;
        self.lines.iter().enumerate().filter_map(move |(at, line)| {
            let line = line.trim();
            if line.starts_with('[') {
                group = Group::of_header(line);
                return None;
            }
            if line.starts_with('#') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            Some(KeyLine {
                group: group?,
                at,
                key: key.trim(),
                value: value.trim(),
            })
        })
    }

    pub(super) fn write(&self, path: &Path) -> io::Result<()> {
        let target = written_path(path)?;
        let folder = target
            .parent()
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "a list path has a folder"))?;
        let mode = fs::metadata(&target).map_or(NEW_LIST_MODE, |metadata| {
            metadata.permissions().mode() & PERMISSION_BITS
        });
        let temporary = temporary_beside(&target);
        let written = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&temporary)
            .and_then(|mut file| {
                file.write_all(self.text().as_bytes())?;
                file.sync_all()
            });
        let placed = written.and_then(|()| fs::rename(&temporary, &target));
        if let Err(error) = placed {
            if let Err(cleanup) = fs::remove_file(&temporary)
                && cleanup.kind() != ErrorKind::NotFound
            {
                log::warn!("{}: {cleanup}", temporary.display());
            }
            return Err(error);
        }
        fs::File::open(folder)?.sync_all()
    }
}

fn written_path(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(target) => Ok(target),
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        Err(error) if fs::symlink_metadata(path).is_ok() => Err(error),
        Err(_) => {
            let folder = path.parent().unwrap_or(Path::new("/"));
            fs::create_dir_all(folder)?;
            Ok(path.to_path_buf())
        }
    }
}

fn temporary_beside(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let suffix: String = iter::repeat_with(fastrand::alphanumeric)
        .take(TEMPORARY_SUFFIX_LENGTH)
        .collect();
    target.with_file_name(format!(".{name}.mars-{suffix}"))
}
