use std::ffi::{OsStr, OsString};
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};

use rustix::fs::{FileType, Mode, OFlags};
use rustix::io::Errno;

use super::clash_list::Answers;
use super::durable::Durable;
use super::fat::{self, Fat};
use super::file_data::{self, DataPath};
use super::job::{ClashAnswer, Halt, ItemError};
use super::metadata;
use super::mounts::MountKind;
use super::placing::{Placed, Placer};
use super::undo::{Fingerprint, Undoable};
use super::walking::{self, Folder};
use super::work::Work;

const SOURCE_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);
const NEW_FILE_FLAGS: OFlags = OFlags::WRONLY
    .union(OFlags::CREATE)
    .union(OFlags::EXCL)
    .union(OFlags::CLOEXEC);
const PRIVATE_FOLDER: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
const PERMISSION_BITS: u32 = 0o777;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Building {
    Fresh,
    Shared,
    Beside,
}

#[derive(Clone, Copy)]
pub(super) struct Landing<'folder> {
    pub into: &'folder Folder,
    pub building: Building,
    pub answer: Option<ClashAnswer>,
    pub as_name: Option<&'folder OsStr>,
}

impl<'folder> Landing<'folder> {
    #[must_use]
    pub(super) fn new(
        into: &'folder Folder,
        building: Building,
        answer: Option<ClashAnswer>,
    ) -> Landing<'folder> {
        Landing {
            into,
            building,
            answer,
            as_name: None,
        }
    }

    #[must_use]
    fn renamed(self, as_name: &'folder OsStr) -> Landing<'folder> {
        Landing {
            answer: Some(ClashAnswer::KeepBoth),
            as_name: Some(as_name),
            ..self
        }
    }

    #[must_use]
    fn named<'name>(&self, name: &'name OsStr) -> &'name OsStr
    where
        'folder: 'name,
    {
        self.as_name.unwrap_or(name)
    }

    #[must_use]
    fn within<'inner>(&self, into: &'inner Folder, building: Building) -> Landing<'inner> {
        Landing::new(into, building, self.answer)
    }
}

pub(super) struct Landed {
    pub folder: PathBuf,
    pub name: OsString,
    pub now_at: PathBuf,
    pub print: Fingerprint,
}

pub(super) struct Copier<'work> {
    pub work: &'work Work,
    pub placer: Placer,
    pub target: MountKind,
    pub skips: usize,
    pub landed: Vec<Landed>,
    pub answers: Answers,
    pub fat: Option<Fat>,
    pub durable: Option<Durable>,
    data: DataPath,
}

impl<'work> Copier<'work> {
    #[must_use]
    pub(super) fn new(work: &'work Work, target: MountKind) -> Copier<'work> {
        Copier {
            work,
            placer: Placer::new(work.id, target),
            target,
            skips: 0,
            landed: Vec::new(),
            answers: Answers::default(),
            fat: None,
            durable: None,
            data: DataPath {
                keeps_holes: target.keeps_holes(),
                syncs_as_it_goes: target.needs_flush(),
            },
        }
    }

    pub(super) fn copy_item(
        &mut self,
        from: &Folder,
        name: &OsStr,
        landing: Landing<'_>,
    ) -> Result<(), Halt> {
        let copied = self.copy_entry(from, name, landing);
        self.work.noted(&from.path_of(name), copied)
    }

    pub(super) fn copy_entry(
        &mut self,
        from: &Folder,
        name: &OsStr,
        landing: Landing<'_>,
    ) -> Result<(), ItemError> {
        let stat = from.stat_of(name)?;
        let proposed = self.fat.and_then(|_| fat::proposed_name(name));
        let landing = match &proposed {
            None => landing,
            Some(_) if self.answers.skips_bad_name(&from.path_of(name)) => {
                self.skips += 1;
                return Ok(());
            }
            Some(proposed) => landing.renamed(proposed),
        };
        match walking::file_type(&stat) {
            FileType::Directory => self.copy_folder(from, name, landing),
            FileType::RegularFile => self.copy_file(from, name, landing),
            FileType::Symlink => self.copy_link(from, name, &stat, landing),
            FileType::Fifo => {
                let Landing { into, building, .. } = landing;
                let made = self.made_name(into, landing.named(name), building);
                let mode = Mode::from_raw_mode(stat.st_mode & PERMISSION_BITS);
                rustix::fs::mknodat(into, &made, FileType::Fifo, mode, 0)?;
                self.landed(landing, &made, name)
            }
            _ => Err(ItemError::Problem {
                code: "special",
                error: Errno::OPNOTSUPP,
            }),
        }
    }

    pub(super) fn link_item(
        &mut self,
        source: &Path,
        into: &Folder,
        answer: Option<ClashAnswer>,
    ) -> Result<(), Halt> {
        let Some(name) = source.file_name() else {
            return Ok(());
        };
        let linked = self.made_link(source, into, name, answer);
        self.work.noted(source, linked)
    }

    fn made_link(
        &mut self,
        source: &Path,
        into: &Folder,
        name: &OsStr,
        answer: Option<ClashAnswer>,
    ) -> Result<(), ItemError> {
        let made = self.made_name(into, name, Building::Shared);
        rustix::fs::symlinkat(source, into, &made)?;
        self.landed(Landing::new(into, Building::Shared, answer), &made, name)
    }

    fn made_name(&mut self, into: &Folder, name: &OsStr, building: Building) -> OsString {
        if building == Building::Fresh {
            return name.to_os_string();
        }
        let temp = self.placer.temp_name(name);
        self.work.journal_temp_folder(&into.path);
        self.placer.track(into, &temp);
        temp
    }

    fn copy_folder(
        &mut self,
        from: &Folder,
        name: &OsStr,
        landing: Landing<'_>,
    ) -> Result<(), ItemError> {
        let Landing { into, building, .. } = landing;
        let source = from.child(name)?;
        let merges = building == Building::Shared
            && landing.as_name.is_none()
            && into
                .stat_of(name)
                .is_ok_and(|existing| walking::is_folder(&existing));
        if merges {
            let target = into.child(name)?;
            self.work.progress.add_item();
            return self.copy_children(&source, landing.within(&target, Building::Shared));
        }
        let made = self.made_name(into, landing.named(name), building);
        rustix::fs::mkdirat(into, &made, Mode::from_raw_mode(PRIVATE_FOLDER))?;
        let target = into.child(&made)?;
        self.work.progress.add_item();
        self.copy_children(&source, landing.within(&target, Building::Fresh))?;
        let stat = source.stat()?;
        self.note_metadata(
            &source.path,
            metadata::copy_metadata(source.as_fd(), &stat, target.as_fd()),
        );
        if let Some(durable) = &mut self.durable {
            durable.folder_changed(&target)?;
        }
        self.landed(landing, &made, name)
    }

    fn copy_children(&mut self, source: &Folder, landing: Landing<'_>) -> Result<(), ItemError> {
        for child in source.names()? {
            self.copy_item(source, &child, landing)?;
        }
        Ok(())
    }

    fn copy_file(
        &mut self,
        from: &Folder,
        name: &OsStr,
        landing: Landing<'_>,
    ) -> Result<(), ItemError> {
        let Landing { into, building, .. } = landing;
        let source = rustix::fs::openat(from, name, SOURCE_FLAGS, Mode::empty())?;
        let stat = rustix::fs::fstat(&source)?;
        if walking::file_type(&stat) != FileType::RegularFile {
            return Err(ItemError::Problem {
                code: "special",
                error: Errno::OPNOTSUPP,
            });
        }
        if let Some(largest) = self.fat.and_then(Fat::largest_file)
            && walking::size_of(&stat) > largest
        {
            self.work.problem(
                &from.path_of(name),
                "too_big",
                "This drive is FAT32, which holds files up to 4 GB; nothing of it was written"
                    .into(),
            );
            return Ok(());
        }
        self.work
            .progress
            .set_current(Some(name.to_string_lossy().into_owned()));
        let made = self.made_name(into, landing.named(name), building);
        let target = rustix::fs::openat(
            into,
            &made,
            NEW_FILE_FLAGS,
            Mode::from_raw_mode(PRIVATE_FILE),
        )?;
        file_data::copy_data(source.as_fd(), &stat, target.as_fd(), self.data, self.work)?;
        self.note_metadata(
            &from.path_of(name),
            metadata::copy_metadata(source.as_fd(), &stat, target.as_fd()),
        );
        if let Some(durable) = &mut self.durable {
            durable.file_written(target.as_fd())?;
        }
        drop(target);
        self.work.progress.add_item();
        self.landed(landing, &made, name)
    }

    fn copy_link(
        &mut self,
        from: &Folder,
        name: &OsStr,
        stat: &rustix::fs::Stat,
        landing: Landing<'_>,
    ) -> Result<(), ItemError> {
        let Landing { into, building, .. } = landing;
        let points_to = rustix::fs::readlinkat(from, name, Vec::new())?;
        let made = self.made_name(into, landing.named(name), building);
        rustix::fs::symlinkat(points_to.as_c_str(), into, &made)?;
        self.note_metadata(
            &from.path_of(name),
            metadata::copy_link_times(into, &made, stat),
        );
        self.work.progress.add_item();
        self.landed(landing, &made, name)
    }

    fn landed(
        &mut self,
        landing: Landing<'_>,
        made: &OsStr,
        name: &OsStr,
    ) -> Result<(), ItemError> {
        let name = landing.named(name);
        let Landing {
            into,
            building,
            answer,
            ..
        } = landing;
        let path = into.path_of(name);
        let answer = match building {
            Building::Fresh => return Ok(()),
            Building::Shared if landing.as_name.is_none() => {
                self.answers.for_existing(&path).or(answer)
            }
            Building::Shared => answer,
            Building::Beside => Some(ClashAnswer::KeepBoth),
        };
        let final_name = match self.placer.place(into, made, name, answer)? {
            Placed::Named(placed) => placed,
            Placed::Replaced { name, old } => {
                if let Some(old) = old {
                    self.work.undoable(Undoable::Trashed(old));
                }
                name
            }
            Placed::Skipped => {
                self.skips += 1;
                return Ok(());
            }
            Placed::KeptBothLate(kept) => {
                self.work.problem(
                    &path,
                    "kept_both",
                    format!(
                        "Another file took this name meanwhile; kept both as {}",
                        kept.to_string_lossy()
                    ),
                );
                kept
            }
            Placed::ReplacedForGood => {
                self.work.problem(
                    &path,
                    "replaced_for_good",
                    "This place can't keep the old file, so it was replaced for good".into(),
                );
                name.to_os_string()
            }
        };
        self.note_landed(into, name, &final_name);
        if let Some(durable) = &mut self.durable {
            durable.folder_changed(into)?;
        }
        Ok(())
    }

    pub(super) fn note_landed(&mut self, into: &Folder, name: &OsStr, final_name: &OsStr) {
        let now_at = into.path_of(final_name);
        if let Ok(print) = Fingerprint::read(&now_at) {
            self.landed.push(Landed {
                folder: into.path.clone(),
                name: name.to_os_string(),
                now_at,
                print,
            });
        }
    }

    fn note_metadata(&self, path: &Path, outcome: Result<(), Errno>) {
        let Err(error) = outcome else {
            return;
        };
        let expected = matches!(error, Errno::OPNOTSUPP | Errno::PERM);
        if self.target.reports_metadata_failures() || !expected {
            self.work.problem(
                path,
                "metadata",
                format!("Its details weren't all kept: {error}"),
            );
        }
    }
}
