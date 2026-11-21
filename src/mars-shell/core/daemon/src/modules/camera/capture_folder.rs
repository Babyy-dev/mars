use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use jiff::Zoned;

use super::capture::CaptureError;
use crate::util::xdg;

const KEPT_FOR: Duration = Duration::from_hours(24);
const UNFINISHED_MARK: &str = ".";
const NAME_TIME: &str = "%Y-%m-%d %H.%M.%S";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Capture {
    Photo,
    Video,
}

impl Capture {
    fn stem(self) -> &'static str {
        match self {
            Capture::Photo => "Photo",
            Capture::Video => "Video",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Capture::Photo => "jpg",
            Capture::Video => "mp4",
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct CaptureFolder {
    path: PathBuf,
}

fn in_folder(path: &Path) -> impl FnOnce(io::Error) -> CaptureError {
    let path = path.to_path_buf();
    move |source| CaptureError::File { path, source }
}

fn modified_before(entry: &fs::DirEntry, cutoff: SystemTime) -> bool {
    entry
        .metadata()
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| modified < cutoff)
}

#[must_use]
pub(super) fn unfinished(video: &Path) -> PathBuf {
    let name = video.file_name().unwrap_or_default().to_string_lossy();
    video.with_file_name(format!("{UNFINISHED_MARK}{name}"))
}

impl CaptureFolder {
    #[must_use]
    pub(super) fn of_user() -> CaptureFolder {
        CaptureFolder {
            path: xdg::dir("XDG_CACHE_HOME", ".cache").join("mars/camera"),
        }
    }

    #[cfg(test)]
    fn at(path: PathBuf) -> CaptureFolder {
        CaptureFolder { path }
    }

    fn files(&self) -> Result<impl Iterator<Item = fs::DirEntry>, CaptureError> {
        let entries = fs::read_dir(&self.path).map_err(in_folder(&self.path))?;
        Ok(entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file())))
    }

    pub(super) fn made_and_pruned(&self, now: SystemTime) -> Result<(), CaptureError> {
        fs::create_dir_all(&self.path).map_err(in_folder(&self.path))?;
        let cutoff = now.checked_sub(KEPT_FOR).unwrap_or(SystemTime::UNIX_EPOCH);
        for old in self.files()?.filter(|entry| modified_before(entry, cutoff)) {
            fs::remove_file(old.path()).map_err(in_folder(&old.path()))?;
        }
        Ok(())
    }

    pub(super) fn unfinished_removed(&self) -> Result<(), CaptureError> {
        if !self.path.is_dir() {
            return Ok(());
        }
        let unfinished = self.files()?.filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(UNFINISHED_MARK)
        });
        for left in unfinished {
            fs::remove_file(left.path()).map_err(in_folder(&left.path()))?;
        }
        Ok(())
    }

    #[must_use]
    pub(super) fn free_path(&self, capture: Capture, at: &Zoned) -> PathBuf {
        let named = format!("{} {}", capture.stem(), at.strftime(NAME_TIME));
        let extension = capture.extension();
        let taken = |path: &Path| path.exists() || unfinished(path).exists();
        let first = self.path.join(format!("{named}.{extension}"));
        if !taken(&first) {
            return first;
        }
        (2..=u32::MAX)
            .map(|count| self.path.join(format!("{named} {count}.{extension}")))
            .find(|path| !taken(path))
            .expect("a folder holds fewer files than there are numbers")
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs::File;

    use jiff::civil::date;
    use jiff::tz::TimeZone;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = env::temp_dir().join(format!("mars-camera-{name}-{}", std::process::id()));
        fs::remove_dir_all(&path).ok();
        path
    }

    #[test]
    fn captures_are_named_by_kind_and_time_and_never_reuse_a_name() {
        let path = scratch("names");
        let folder = CaptureFolder::at(path.clone());
        folder.made_and_pruned(SystemTime::now()).unwrap();
        let at = date(2026, 11, 21)
            .at(1, 30, 12, 0)
            .to_zoned(TimeZone::UTC)
            .unwrap();
        let photo = folder.free_path(Capture::Photo, &at);
        assert_eq!(photo, path.join("Photo 2026-11-21 01.30.12.jpg"));
        fs::write(&photo, "taken").unwrap();
        assert_eq!(
            folder.free_path(Capture::Photo, &at),
            path.join("Photo 2026-11-21 01.30.12 2.jpg")
        );
        let video = folder.free_path(Capture::Video, &at);
        assert_eq!(video, path.join("Video 2026-11-21 01.30.12.mp4"));
        fs::write(unfinished(&video), "recording").unwrap();
        assert_eq!(
            folder.free_path(Capture::Video, &at),
            path.join("Video 2026-11-21 01.30.12 2.mp4")
        );
        fs::remove_dir_all(&path).unwrap();
    }

    #[test]
    fn files_older_than_a_day_and_unfinished_clips_are_removed() {
        let path = scratch("prune");
        fs::create_dir_all(&path).unwrap();
        let now = SystemTime::now();
        let old = path.join("Photo old.jpg");
        let fresh = path.join("Photo fresh.jpg");
        let left = unfinished(&path.join("Video left.mp4"));
        for file in [&old, &fresh, &left] {
            fs::write(file, "x").unwrap();
        }
        let two_days_ago = now - KEPT_FOR * 2;
        File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(two_days_ago)
            .unwrap();
        let folder = CaptureFolder::at(path.clone());
        folder.made_and_pruned(now).unwrap();
        assert!(!old.exists());
        assert!(fresh.exists());
        assert!(left.exists(), "a running clip's file is fresh");
        folder.unfinished_removed().unwrap();
        assert!(!left.exists());
        assert!(fresh.exists());
        fs::remove_dir_all(&path).unwrap();
    }
}
