use std::fs::{self, Metadata};
use std::io;
use std::num::NonZeroU64;
use std::path::Path;
use std::time::SystemTime;

use crate::file_name::FileName;
use crate::limits;
use crate::lock::{self, LockError};
use crate::relative_folder::RelativeFolder;
use crate::removal::{self, Recheck, Removal};
use crate::run::{Mode, Outcome, RunError};
use crate::survey::{self, SurveyError, SurveyedFile};

pub(crate) struct UnusedFile {
    pub folder: RelativeFolder,
    pub file: FileName,
    pub marker: FileName,
    pub lock: Option<FileName>,
    pub max_age_days: NonZeroU64,
}

enum Entry {
    Missing,
    Plain(SurveyedFile),
    NotPlain,
}

struct Removable {
    file: Option<SurveyedFile>,
    marker: SurveyedFile,
}

impl UnusedFile {
    pub(crate) fn run(
        &self,
        state: &Path,
        mode: Mode,
        now: SystemTime,
    ) -> Result<Outcome, RunError> {
        let folder = self.folder.under(state);
        if survey::real_folder(&folder)?.is_none() {
            return Ok(Outcome::default());
        }
        let file = entry(&self.file.in_folder(&folder))?;
        let marker = entry(&self.marker.in_folder(&folder))?;
        let mut outcome = Outcome::default();
        for present in [&file, &marker] {
            if let Entry::Plain(present) = present {
                outcome.left.add(present);
            }
        }
        let Some(removable) = self.removable(file, marker, now) else {
            return Ok(outcome);
        };
        match mode {
            Mode::DryRun => {
                for file in removable.file.into_iter().chain([removable.marker]) {
                    outcome.left.subtract(&file);
                    outcome.removed.push(file);
                }
            }
            Mode::Remove => self.remove_locked(&folder, removable, now, &mut outcome)?,
        }
        Ok(outcome)
    }

    fn removable(&self, file: Entry, marker: Entry, now: SystemTime) -> Option<Removable> {
        let Entry::Plain(marker) = marker else {
            return None;
        };
        if !self.unused_long_enough(marker.modified, now) {
            return None;
        }
        let file = match file {
            Entry::Missing => None,
            Entry::Plain(file) if !removal::in_grace(file.last_used, now) => Some(file),
            Entry::Plain(_) | Entry::NotPlain => return None,
        };
        Some(Removable { file, marker })
    }

    fn unused_long_enough(&self, unused_since: SystemTime, now: SystemTime) -> bool {
        removal::elapsed_since(unused_since, now) > limits::days(self.max_age_days)
    }

    fn marker_still_old(&self, marker: &Metadata, now: SystemTime) -> io::Result<bool> {
        Ok(self.unused_long_enough(marker.modified()?, now))
    }

    fn remove_locked(
        &self,
        folder: &Path,
        removable: Removable,
        now: SystemTime,
        outcome: &mut Outcome,
    ) -> Result<(), LockError> {
        let _held = match &self.lock {
            Some(lock) => match lock::lock_unless_busy(&lock.in_folder(folder))? {
                Some(held) => Some(held),
                None => return Ok(()),
            },
            None => None,
        };
        self.remove(removable, now, outcome);
        Ok(())
    }

    fn remove(&self, removable: Removable, now: SystemTime, outcome: &mut Outcome) {
        let Removable { file, marker } = removable;
        if let Some(file) = file {
            if !self.marker_still_marks(&marker, now, outcome) {
                return;
            }
            let removal = removal::remove_if_unchanged(&file, now);
            if !gone_after(file, removal, outcome) {
                return;
            }
        }
        let removal = removal::remove_if(&marker, |metadata| self.marker_still_old(metadata, now));
        gone_after(marker, removal, outcome);
    }

    fn marker_still_marks(
        &self,
        marker: &SurveyedFile,
        now: SystemTime,
        outcome: &mut Outcome,
    ) -> bool {
        let checked = removal::recheck(marker).and_then(|recheck| match recheck {
            Recheck::Same(metadata) => self.marker_still_old(&metadata, now),
            Recheck::Replaced => Ok(false),
            Recheck::Gone => {
                outcome.left.subtract(marker);
                Ok(false)
            }
        });
        checked.unwrap_or_else(|source| {
            outcome.failures.push(RunError::Rechecking {
                path: marker.path.clone(),
                source,
            });
            false
        })
    }
}

fn entry(path: &Path) -> Result<Entry, SurveyError> {
    let reading = |source| SurveyError::Reading {
        path: path.to_path_buf(),
        source,
    };
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Entry::Missing),
        Err(source) => return Err(reading(source)),
    };
    if !metadata.is_file() {
        return Ok(Entry::NotPlain);
    }
    survey::surveyed_file(path, &metadata)
        .map(Entry::Plain)
        .map_err(reading)
}

fn gone_after(file: SurveyedFile, removal: io::Result<Removal>, outcome: &mut Outcome) -> bool {
    match removal {
        Ok(Removal::Removed) => {
            outcome.left.subtract(&file);
            outcome.removed.push(file);
            true
        }
        Ok(Removal::Gone) => {
            outcome.left.subtract(&file);
            true
        }
        Ok(Removal::Changed) => false,
        Err(source) => {
            outcome.failures.push(RunError::RemovingFile {
                path: file.path,
                source,
            });
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs::{File, FileTimes};
    use std::path::PathBuf;
    use std::process;
    use std::time::Duration;

    use super::*;
    use crate::totals::Totals;

    const LONG_AGO: Duration = Duration::from_hours(24 * 3);
    const MODEL: &str = "model.onnx";
    const MARKER: &str = "model.unused-since";

    struct Scratch {
        folder: PathBuf,
    }

    impl Scratch {
        fn new(test: &str) -> Scratch {
            let folder =
                env::temp_dir().join(format!("mars-cleanup-unused-{}-{test}", process::id()));
            fs::remove_dir_all(&folder).ok();
            fs::create_dir_all(&folder).unwrap();
            Scratch { folder }
        }

        fn long_unused(&self, name: &str) -> PathBuf {
            let path = self.folder.join(name);
            let long_ago = SystemTime::now() - LONG_AGO;
            let times = FileTimes::new()
                .set_accessed(long_ago)
                .set_modified(long_ago);
            File::create(&path).unwrap().set_times(times).unwrap();
            path
        }

        fn surveyed_long_unused(&self, name: &str) -> SurveyedFile {
            let path = self.long_unused(name);
            survey::surveyed_file(&path, &fs::symlink_metadata(&path).unwrap()).unwrap()
        }

        fn surveyed_model_and_marker(&self) -> Removable {
            Removable {
                file: Some(self.surveyed_long_unused(MODEL)),
                marker: self.surveyed_long_unused(MARKER),
            }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.folder).ok();
        }
    }

    fn unused_model() -> UnusedFile {
        UnusedFile {
            folder: "models".parse().unwrap(),
            file: MODEL.parse().unwrap(),
            marker: MARKER.parse().unwrap(),
            lock: None,
            max_age_days: NonZeroU64::MIN,
        }
    }

    fn outcome_holding(removable: &Removable) -> Outcome {
        let mut outcome = Outcome::default();
        outcome.left.add(removable.file.as_ref().unwrap());
        outcome.left.add(&removable.marker);
        outcome
    }

    #[test]
    fn a_marker_removed_after_the_survey_keeps_the_file_and_is_no_longer_counted() {
        let scratch = Scratch::new("marker-removed");
        let removable = scratch.surveyed_model_and_marker();
        let mut outcome = outcome_holding(&removable);
        let mut model_only = Totals::default();
        model_only.add(removable.file.as_ref().unwrap());
        fs::remove_file(&removable.marker.path).unwrap();
        unused_model().remove(removable, SystemTime::now(), &mut outcome);
        assert!(scratch.folder.join(MODEL).exists());
        assert_eq!(outcome.left, model_only);
    }

    #[test]
    fn a_marker_made_again_after_the_survey_keeps_the_file_and_the_new_marker() {
        let scratch = Scratch::new("marker-made-again");
        let removable = scratch.surveyed_model_and_marker();
        let mut outcome = outcome_holding(&removable);
        let marker_path = removable.marker.path.clone();
        fs::remove_file(&marker_path).unwrap();
        File::create(&marker_path).unwrap();
        unused_model().remove(removable, SystemTime::now(), &mut outcome);
        assert!(scratch.folder.join(MODEL).exists());
        assert!(marker_path.exists());
    }

    #[test]
    fn a_model_replaced_after_the_survey_keeps_the_new_model_and_the_marker() {
        let scratch = Scratch::new("model-replaced");
        let removable = scratch.surveyed_model_and_marker();
        let mut outcome = outcome_holding(&removable);
        let replacement = scratch.long_unused("model.onnx.download");
        fs::rename(&replacement, scratch.folder.join(MODEL)).unwrap();
        unused_model().remove(removable, SystemTime::now(), &mut outcome);
        assert!(scratch.folder.join(MODEL).exists());
        assert!(scratch.folder.join(MARKER).exists());
        assert!(outcome.removed.is_empty());
    }

    #[test]
    fn an_unchanged_marker_lets_the_file_and_then_the_marker_go() {
        let scratch = Scratch::new("unchanged");
        let removable = scratch.surveyed_model_and_marker();
        let mut outcome = outcome_holding(&removable);
        unused_model().remove(removable, SystemTime::now(), &mut outcome);
        assert_eq!(outcome.left, Totals::default());
        let removed: Vec<_> = outcome.removed.iter().map(|file| &file.path).collect();
        assert_eq!(
            removed,
            [&scratch.folder.join(MODEL), &scratch.folder.join(MARKER)]
        );
    }
}
