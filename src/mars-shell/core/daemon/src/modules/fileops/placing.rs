use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use rustix::fs::RenameFlags;
use rustix::io::Errno;

use super::super::files::trash::{self, Trashed};
use super::job::{ClashAnswer, ItemError, JobId};
use super::mounts::MountKind;
use super::removing;
use super::walking::{self, Folder};
use crate::util::arrivals::PART_MARK;

const LONGEST_NAME_BYTES: usize = 255;
const WHOLE_SUFFIXES: &[&str] = &[".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2"];

#[derive(Debug)]
pub(super) enum Placed {
    Named(OsString),
    Replaced {
        name: OsString,
        old: Option<Trashed>,
    },
    Skipped,
    KeptBothLate(OsString),
    ReplacedForGood,
}

pub(super) struct Placer {
    job: JobId,
    target: MountKind,
    unplaced: Vec<(PathBuf, OsString)>,
}

impl Placer {
    #[must_use]
    pub(super) fn new(job: JobId, target: MountKind) -> Placer {
        Placer {
            job,
            target,
            unplaced: Vec::new(),
        }
    }

    #[must_use]
    pub(super) fn temp_name(&self, name: &OsStr) -> OsString {
        let suffix = format!("{PART_MARK}{}", self.job);
        let room = LONGEST_NAME_BYTES - 1 - suffix.len();
        let kept = &name.as_bytes()[..name.len().min(room)];
        let mut temp = b".".to_vec();
        temp.extend_from_slice(kept);
        temp.extend_from_slice(suffix.as_bytes());
        OsString::from_vec(temp)
    }

    pub(super) fn track(&mut self, folder: &Folder, temp: &OsStr) {
        self.unplaced
            .push((folder.path.clone(), temp.to_os_string()));
    }

    pub(super) fn clean_up(&mut self) -> Result<(), ItemError> {
        while let Some((folder, temp)) = self.unplaced.pop() {
            let folder = Folder::open(&folder)?;
            match removing::remove_tree(&folder, &temp, None) {
                Ok(()) | Err(ItemError::Problem { code: "gone", .. }) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    pub(super) fn place(
        &mut self,
        folder: &Folder,
        temp: &OsStr,
        name: &OsStr,
        answer: Option<ClashAnswer>,
    ) -> Result<Placed, ItemError> {
        let placed = match self.renamed(folder, temp, folder, name) {
            Ok(()) => Placed::Named(name.to_os_string()),
            Err(Errno::EXIST) => self.clashed(folder, temp, name, answer)?,
            Err(error) => return Err(error.into()),
        };
        self.unplaced
            .retain(|(path, unplaced)| !(path == &folder.path && unplaced == temp));
        Ok(placed)
    }

    pub(super) fn renamed(
        &self,
        from: &Folder,
        made: &OsStr,
        into: &Folder,
        name: &OsStr,
    ) -> Result<(), Errno> {
        match rustix::fs::renameat_with(from, made, into, name, RenameFlags::NOREPLACE) {
            Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP)
                if self.target.may_check_then_rename() =>
            {
                if into.stat_of(name).is_ok() {
                    return Err(Errno::EXIST);
                }
                rustix::fs::renameat(from, made, into, name)
            }
            other => other,
        }
    }

    fn clashed(
        &self,
        folder: &Folder,
        temp: &OsStr,
        name: &OsStr,
        answer: Option<ClashAnswer>,
    ) -> Result<Placed, ItemError> {
        match answer {
            Some(ClashAnswer::Skip) => {
                removing::remove_tree(folder, temp, None)?;
                Ok(Placed::Skipped)
            }
            Some(ClashAnswer::Replace) if replaceable(folder, temp, name)? => {
                self.replaced(folder, temp, name)
            }
            Some(_) => Ok(Placed::Named(self.kept_both(folder, temp, folder, name)?)),
            None => Ok(Placed::KeptBothLate(
                self.kept_both(folder, temp, folder, name)?,
            )),
        }
    }

    pub(super) fn kept_both(
        &self,
        from: &Folder,
        made: &OsStr,
        into: &Folder,
        name: &OsStr,
    ) -> Result<OsString, Errno> {
        let mut number = 2;
        loop {
            let candidate = numbered(name, number);
            match self.renamed(from, made, into, &candidate) {
                Ok(()) => return Ok(candidate),
                Err(Errno::EXIST) => number += 1,
                Err(error) => return Err(error),
            }
        }
    }

    fn replaced(&self, folder: &Folder, temp: &OsStr, name: &OsStr) -> Result<Placed, ItemError> {
        match rustix::fs::renameat_with(folder, temp, folder, name, RenameFlags::EXCHANGE) {
            Ok(()) => {
                let old = put_away_replaced(folder, temp, &folder.path_of(name))?;
                Ok(Placed::Replaced {
                    name: name.to_os_string(),
                    old,
                })
            }
            Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP)
                if self.target.may_rename_over() =>
            {
                rustix::fs::renameat(folder, temp, folder, name)?;
                Ok(Placed::ReplacedForGood)
            }
            Err(error) => Err(error.into()),
        }
    }
}

fn replaceable(folder: &Folder, temp: &OsStr, name: &OsStr) -> Result<bool, Errno> {
    let ours = folder.stat_of(temp)?;
    let theirs = folder.stat_of(name)?;
    Ok(!walking::is_folder(&ours) && !walking::is_folder(&theirs))
}

pub(super) fn put_away_replaced(
    folder: &Folder,
    now_at: &OsStr,
    original: &Path,
) -> Result<Option<Trashed>, ItemError> {
    let current = folder.path_of(now_at);
    match trash::usable_place(&current, &trash::mount_table()) {
        Ok(place) => Ok(Some(trash::trashed_as(&current, original, &place)?)),
        Err(_) => removing::remove_tree(folder, now_at, None).map(|()| None),
    }
}

#[must_use]
pub(super) fn numbered(name: &OsStr, number: u32) -> OsString {
    let bytes = name.as_bytes();
    let lower = bytes.to_ascii_lowercase();
    let suffix_at = WHOLE_SUFFIXES
        .iter()
        .find(|suffix| lower.ends_with(suffix.as_bytes()) && lower.len() > suffix.len())
        .map(|suffix| bytes.len() - suffix.len())
        .or_else(|| {
            bytes
                .iter()
                .rposition(|byte| *byte == b'.')
                .filter(|at| *at > 0)
        })
        .unwrap_or(bytes.len());
    let mut numbered = bytes[..suffix_at].to_vec();
    numbered.extend_from_slice(format!(" {number}").as_bytes());
    numbered.extend_from_slice(&bytes[suffix_at..]);
    OsString::from_vec(numbered)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str, number: u32) -> String {
        numbered(OsStr::new(name), number)
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn numbers_go_before_the_extension_and_tar_suffixes_stay_whole() {
        assert_eq!(named("photo.jpg", 2), "photo 2.jpg");
        assert_eq!(named("backup.tar.gz", 2), "backup 2.tar.gz");
        assert_eq!(named("Notes", 3), "Notes 3");
        assert_eq!(named(".bashrc", 2), ".bashrc 2");
        assert_eq!(named("a.b.c", 2), "a.b 2.c");
    }

    #[test]
    fn temp_names_are_hidden_marked_and_fit_a_name() {
        let placer = Placer::new(JobId(7), MountKind::Local);
        assert_eq!(placer.temp_name(OsStr::new("a.txt")), ".a.txt.mars-part-7");
        let long = "x".repeat(255);
        assert_eq!(placer.temp_name(OsStr::new(&long)).len(), 255);
    }
}
