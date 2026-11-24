use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::util::fingerprint::Fingerprint;

#[derive(Default)]
pub(super) struct WentIn {
    prints: HashMap<PathBuf, Fingerprint>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Fate {
    Trash,
    Changed,
}

impl WentIn {
    pub(super) fn record(&mut self, source: &Path) {
        let Ok(print) = Fingerprint::read(source) else {
            return;
        };
        self.prints.insert(source.to_path_buf(), print);
        if print.is_folder() {
            for child in children(source) {
                self.record(&child);
            }
        }
    }

    pub(super) fn held_back(&mut self, source: &Path) {
        self.prints.retain(|path, _| !path.starts_with(source));
    }

    #[must_use]
    pub(super) fn fates(&self, source: &Path) -> Vec<(PathBuf, Fate)> {
        let mut fates = Vec::new();
        self.sorted(source, &mut fates);
        fates
    }

    fn sorted(&self, source: &Path, fates: &mut Vec<(PathBuf, Fate)>) {
        let Some(print) = self.prints.get(source) else {
            return;
        };
        if self.whole(source) {
            fates.push((source.to_path_buf(), Fate::Trash));
        } else if print.is_folder() {
            for child in children(source) {
                self.sorted(&child, fates);
            }
        } else if Fingerprint::read(source).is_ok() {
            fates.push((source.to_path_buf(), Fate::Changed));
        }
    }

    fn whole(&self, source: &Path) -> bool {
        let Some(print) = self.prints.get(source) else {
            return false;
        };
        Fingerprint::read(source).is_ok_and(|now| now.untouched(print))
            && (!print.is_folder() || children(source).iter().all(|child| self.whole(child)))
    }
}

fn children(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::tests::Scratch;
    use super::*;

    fn sorted_fates(went_in: &WentIn, source: &Path, root: &Path) -> Vec<(String, Fate)> {
        let mut fates: Vec<(String, Fate)> = went_in
            .fates(source)
            .into_iter()
            .map(|(path, fate)| {
                let shown = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                (shown, fate)
            })
            .collect();
        fates.sort_by(|one, other| one.0.cmp(&other.0));
        fates
    }

    #[test]
    fn an_untouched_folder_goes_whole() {
        let scratch = Scratch::new("went-in-whole");
        let dir = scratch.dir("dir");
        fs::write(dir.join("b.txt"), "b").unwrap();
        let mut went_in = WentIn::default();
        went_in.record(&dir);

        assert_eq!(
            sorted_fates(&went_in, &dir, &scratch.0),
            [("dir".to_string(), Fate::Trash)]
        );
    }

    #[test]
    fn what_changed_arrived_or_was_held_back_stays_and_what_vanished_is_no_matter() {
        let scratch = Scratch::new("went-in-parts");
        let dir = scratch.dir("dir");
        for name in ["same.txt", "edited.txt", "vanished.txt", "skipped.txt"] {
            fs::write(dir.join(name), "before").unwrap();
        }
        let mut went_in = WentIn::default();
        went_in.record(&dir);
        went_in.held_back(&dir.join("skipped.txt"));
        fs::write(dir.join("edited.txt"), "after, and longer").unwrap();
        fs::remove_file(dir.join("vanished.txt")).unwrap();
        fs::write(dir.join("arrived.txt"), "new").unwrap();

        assert_eq!(
            sorted_fates(&went_in, &dir, &scratch.0),
            [
                ("dir/edited.txt".to_string(), Fate::Changed),
                ("dir/same.txt".to_string(), Fate::Trash),
            ]
        );
    }

    #[test]
    fn a_source_that_never_went_in_has_no_fate() {
        let scratch = Scratch::new("went-in-none");
        let file = scratch.0.join("a.txt");
        fs::write(&file, "a").unwrap();
        let went_in = WentIn::default();

        assert!(went_in.fates(&file).is_empty());
    }
}
