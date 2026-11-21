use std::path::PathBuf;

use mars_link_files::Failure;
use mars_link_files::FileInfo;
use mars_link_files::FileKind;
use mars_link_files::Outcome;
use mars_link_files::Refusal;
use mars_link_files::mime_for;

use super::CANCELED;
use super::DONE;
use super::FAILED;
use super::Job;
use super::REFUSED;

pub(crate) const UNKNOWN_DEVICE: &str = "A device";
const KILO: f64 = 1000.0;
const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];

pub(super) struct Ending {
    pub(super) summary: Option<String>,
    pub(super) body: String,
    pub(super) detail: String,
    pub(super) opens: Option<PathBuf>,
}

pub(super) fn what(files: &[FileInfo]) -> String {
    if let [one] = files {
        return one.name.clone();
    }
    let mimes = files.iter().map(|file| {
        if file.mime.is_empty() {
            mime_for(&file.name)
        } else {
            file.mime.as_str()
        }
    });
    let count = files.len();
    match FileKind::shared(mimes) {
        FileKind::Photo => format!("{count} photos"),
        FileKind::Video => format!("{count} videos"),
        FileKind::Other => format!("{count} files"),
    }
}

pub(super) fn progress(job: &Job) -> String {
    let what = what(&job.files);
    if job.sending {
        format!("Sending {what} to {}", job.device)
    } else {
        format!("Receiving {what} from {}", job.device)
    }
}

pub(super) fn amount(done: u64, total: u64) -> String {
    format!("{} of {}", bytes(done), bytes(total))
}

pub(super) fn couldnt_receive(files: &[FileInfo], device: &str) -> String {
    format!("Couldn't receive {} from {device}", what(files))
}

pub(super) fn no_room_here(free: u64, total: u64) -> String {
    format!(
        "This laptop has {} free; they need {}",
        bytes(free),
        bytes(total)
    )
}

pub(crate) fn bytes(count: u64) -> String {
    let mut value = count as f64;
    if value < KILO {
        return format!("{count} bytes");
    }
    let mut unit = UNITS[0];
    for next in UNITS {
        value /= KILO;
        unit = next;
        if value < KILO {
            break;
        }
    }
    if value < 10.0 {
        format!("{value:.1} {unit}")
    } else {
        format!("{value:.0} {unit}")
    }
}

pub(super) fn ending(job: &Job, outcome: Outcome) -> (&'static str, Ending) {
    let what = what(&job.files);
    let device = &job.device;
    let failed_summary = if job.sending {
        format!("Couldn't send {what} to {device}")
    } else {
        format!("Couldn't receive {what} from {device}")
    };
    match outcome {
        Outcome::Done if job.sending => (DONE, plain(format!("Sent {what} to {device}"), "")),
        Outcome::Done => (DONE, saved(job, &what)),
        Outcome::Canceled { here: true } => (
            CANCELED,
            Ending {
                summary: None,
                body: String::new(),
                detail: "canceled".to_owned(),
                opens: None,
            },
        ),
        Outcome::Canceled { here: false } => {
            let summary = if job.sending {
                format!("Didn't send {what}")
            } else {
                format!("Didn't receive {what}")
            };
            (CANCELED, plain(summary, &format!("Canceled on {device}")))
        }
        Outcome::Refused(Refusal::NoSpace { free }) => {
            let body = format!(
                "{device} has {} free; this needs {}",
                bytes(free),
                bytes(job.total)
            );
            (REFUSED, plain(failed_summary, &body))
        }
        Outcome::Refused(Refusal::Declined) => (
            REFUSED,
            plain(failed_summary, &format!("{device} declined it")),
        ),
        Outcome::Failed(failure) => (FAILED, plain(failed_summary, &reason(failure, job))),
    }
}

fn plain(summary: String, body: &str) -> Ending {
    let detail = if body.is_empty() {
        summary.clone()
    } else {
        body.to_owned()
    };
    Ending {
        summary: Some(summary),
        body: body.to_owned(),
        detail,
        opens: None,
    }
}

fn saved(job: &Job, what: &str) -> Ending {
    let from = format!("From {}", job.device);
    if let [only] = job.saved.as_slice() {
        let path = PathBuf::from(only);
        let name = path.file_name().map_or_else(
            || what.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        return Ending {
            summary: Some(format!("Saved {name}")),
            body: from,
            detail: only.clone(),
            opens: Some(path),
        };
    }
    let folder = job.folder.clone();
    Ending {
        summary: Some(format!("Saved {what}")),
        body: from,
        detail: folder
            .as_ref()
            .map(|folder| folder.display().to_string())
            .unwrap_or_default(),
        opens: folder,
    }
}

fn reason(failure: Failure, job: &Job) -> String {
    let words = match failure {
        Failure::LinkLost => format!("The link to {} was lost", job.device),
        Failure::NotLinked => format!("{} isn't linked", job.device),
        Failure::NoAnswer => format!("{} didn't answer", job.device),
        other => capitalized(&other.to_string()),
    };
    let kept = job.saved.len();
    if job.sending || kept == 0 {
        return words;
    }
    format!("{words} ({kept} of {} saved)", job.files.len())
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> FileInfo {
        FileInfo {
            name: name.to_owned(),
            size: 1,
            mime: String::new(),
        }
    }

    #[test]
    fn several_files_are_counted_by_kind() {
        assert_eq!(what(&[file("boarding-pass.pdf")]), "boarding-pass.pdf");
        assert_eq!(what(&[file("a.jpg"), file("b.HEIC")]), "2 photos");
        assert_eq!(what(&[file("a.mp4"), file("b.mov")]), "2 videos");
        assert_eq!(what(&[file("a.jpg"), file("b.pdf")]), "2 files");
    }

    #[test]
    fn sizes_read_like_people_say_them() {
        assert_eq!(bytes(512), "512 bytes");
        assert_eq!(bytes(1_234), "1.2 KB");
        assert_eq!(bytes(120_000_000), "120 MB");
        assert_eq!(bytes(1_200_000_000), "1.2 GB");
    }
}
