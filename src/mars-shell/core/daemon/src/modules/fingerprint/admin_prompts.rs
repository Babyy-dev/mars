use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use rustix::fs::OFlags;

use crate::mailbox::CmdError;
use crate::util::inotify::{self, Event, Inotify};
use crate::util::root_socket::{self, RootFailure};

use super::refusals::NOT_INSTALLED;

pub(super) const SOCKET: &str = "run/mars/fingerprint.sock";
const PAM_DIR: &str = "etc/pam.d";
const PAM_FILE_NAME: &str = "polkit-1";
const MARKER: &str = "#%PAM-1.0 written by /etc/mars/fingerprint";
const PAM_MOST_BYTES: u64 = 65536;
const TURN_ON: &str = "admin-prompts on";
const TURN_OFF: &str = "admin-prompts off";
const DENIED: &str = "denied";
const HAND_WRITTEN: &str = "refused: /etc/pam.d/polkit-1 was changed by hand";
const FPRINTD_MISSING: &str = "refused: fprintd isn't installed";
const FAILED_PREFIX: &str = "failed:";
const FAILED: &str = "failed";
pub(super) const NOT_SET_UP: &str =
    "Fingerprint for administrator prompts isn't set up yet: run setup.sh.";
const CHANGED_BY_HAND: &str = "The administrator prompts' PAM file was changed by hand";
const NOT_ALLOWED: &str = "Not changed: the password wasn't given";
const UNANSWERED: &str = "The fingerprint helper didn't answer.";
const SERVICE_TIMEOUT_START_SEC: Duration = Duration::from_mins(6);
const PAST_THE_HELPER: Duration = Duration::from_secs(10);
const PASSWORD_ASK_WITHIN: Duration = SERVICE_TIMEOUT_START_SEC.saturating_add(PAST_THE_HELPER);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct AdminPrompts {
    pub(super) on: bool,
    pub(super) unavailable: Option<&'static str>,
}

#[must_use]
pub(super) fn read(root: &Path) -> AdminPrompts {
    let stack = root.join(PAM_DIR).join(PAM_FILE_NAME);
    let present = fs::symlink_metadata(&stack).is_ok();
    let on = present && marked(&stack);
    let unavailable = if !root.join(SOCKET).exists() {
        Some(NOT_SET_UP)
    } else if present && !on {
        Some(CHANGED_BY_HAND)
    } else {
        None
    };
    AdminPrompts { on, unavailable }
}

fn marked(stack: &Path) -> bool {
    let Ok(file) = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits().cast_signed())
        .open(stack)
    else {
        return false;
    };
    if !file.metadata().is_ok_and(|found| found.is_file()) {
        return false;
    }
    let mut bytes = Vec::new();
    if file
        .take(PAM_MOST_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .is_err()
    {
        return false;
    }
    String::from_utf8(bytes).is_ok_and(|text| {
        text.lines()
            .next()
            .is_some_and(|first| first.starts_with(MARKER))
    })
}

pub(super) fn change(root: &Path, on: bool) -> Result<(), CmdError> {
    let request = if on { TURN_ON } else { TURN_OFF };
    root_socket::asked(&root.join(SOCKET), request, PASSWORD_ASK_WITHIN)
        .map_err(|failure| refusal(&failure))
}

fn refusal(failure: &RootFailure) -> CmdError {
    if failure.is_not_set_up() {
        return CmdError::unavailable(NOT_SET_UP.into());
    }
    match failure {
        RootFailure::Refused(reason) if reason == DENIED => CmdError::denied(NOT_ALLOWED.into()),
        RootFailure::Refused(reason) if reason == HAND_WRITTEN => {
            CmdError::new(FAILED, CHANGED_BY_HAND.into())
        }
        RootFailure::Refused(reason) if reason == FPRINTD_MISSING => {
            CmdError::unavailable(NOT_INSTALLED.into())
        }
        RootFailure::Refused(reason) => match reason.strip_prefix(FAILED_PREFIX) {
            Some(said) => CmdError::new(FAILED, said.trim().to_string()),
            None => CmdError::new(FAILED, failure.to_string()),
        },
        RootFailure::Unanswered => CmdError::new(FAILED, UNANSWERED.into()),
        RootFailure::Io(_) => CmdError::new(FAILED, failure.to_string()),
    }
}

pub(super) struct PamWatch {
    events: Inotify,
}

impl PamWatch {
    #[must_use]
    pub(super) fn of(root: &Path) -> Option<PamWatch> {
        let dir = root.join(PAM_DIR);
        let events = Inotify::new()
            .and_then(|events| events.add(&dir, inotify::dir_changes()).map(|_| events))
            .inspect_err(|error| {
                log::info!("fingerprint: not following {}: {error}", dir.display());
            })
            .ok()?;
        Some(PamWatch { events })
    }

    pub(super) async fn changed(&self) -> io::Result<bool> {
        let events = self.events.events().await?;
        Ok(events.iter().any(concerns_the_stack))
    }
}

fn concerns_the_stack(event: &Event) -> bool {
    event.name_text() == Some(PAM_FILE_NAME)
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::os::unix::fs as unix_fs;
    use std::process;

    use super::*;

    #[test]
    fn only_a_stack_with_the_marker_first_is_on() {
        let root = env::temp_dir().join(format!("mars-fingerprint-pam-{}", process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join(PAM_DIR)).unwrap();
        let stack = root.join(PAM_DIR).join(PAM_FILE_NAME);
        assert!(!read(&root).on);
        fs::write(&stack, "#%PAM-1.0\nauth include system-auth\n").unwrap();
        assert!(!read(&root).on);
        fs::write(
            &stack,
            format!("{MARKER} (Settings > Fingerprint)\nauth include system-auth\n"),
        )
        .unwrap();
        let read_on = read(&root);
        fs::write(&stack, format!("auth include system-auth\n{MARKER}\n")).unwrap();
        let marker_later = read(&root);
        fs::create_dir_all(root.join("run/mars")).unwrap();
        fs::write(root.join(SOCKET), "").unwrap();
        let hand_written = read(&root);
        fs::remove_file(&stack).unwrap();
        let absent = read(&root);
        fs::remove_dir_all(&root).unwrap();
        assert!(read_on.on);
        assert_eq!(read_on.unavailable, Some(NOT_SET_UP));
        assert!(!marker_later.on);
        assert_eq!(
            hand_written,
            AdminPrompts {
                on: false,
                unavailable: Some(CHANGED_BY_HAND)
            }
        );
        assert_eq!(
            absent,
            AdminPrompts {
                on: false,
                unavailable: None
            }
        );
    }

    #[test]
    fn a_link_or_a_folder_is_never_on_even_to_a_marked_stack() {
        let root = env::temp_dir().join(format!("mars-fingerprint-pam-link-{}", process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join(PAM_DIR)).unwrap();
        fs::create_dir_all(root.join("run/mars")).unwrap();
        fs::write(root.join(SOCKET), "").unwrap();
        let elsewhere = root.join("elsewhere");
        fs::write(&elsewhere, format!("{MARKER}\nauth include system-auth\n")).unwrap();
        let stack = root.join(PAM_DIR).join(PAM_FILE_NAME);
        unix_fs::symlink(&elsewhere, &stack).unwrap();
        let linked = read(&root);
        fs::remove_file(&stack).unwrap();
        fs::create_dir(&stack).unwrap();
        let folder = read(&root);
        fs::remove_dir_all(&root).unwrap();
        let by_hand = AdminPrompts {
            on: false,
            unavailable: Some(CHANGED_BY_HAND),
        };
        assert_eq!(linked, by_hand);
        assert_eq!(folder, by_hand);
    }

    #[test]
    fn the_helpers_answers_become_the_contracts_refusals() {
        let denied = refusal(&RootFailure::Refused(DENIED.into()));
        assert_eq!((denied.code, denied.msg.as_str()), ("denied", NOT_ALLOWED));
        let by_hand = refusal(&RootFailure::Refused(HAND_WRITTEN.into()));
        assert_eq!(
            (by_hand.code, by_hand.msg.as_str()),
            ("failed", CHANGED_BY_HAND)
        );
        let no_fprintd = refusal(&RootFailure::Refused(FPRINTD_MISSING.into()));
        assert_eq!(
            (no_fprintd.code, no_fprintd.msg.as_str()),
            ("unavailable", NOT_INSTALLED)
        );
        let odd = refusal(&RootFailure::Refused(
            "refused: not a fingerprint request".into(),
        ));
        assert_eq!(
            (odd.code, odd.msg.as_str()),
            ("failed", "refused: not a fingerprint request")
        );
        let failed = refusal(&RootFailure::Refused("failed: disk full".into()));
        assert_eq!((failed.code, failed.msg.as_str()), ("failed", "disk full"));
        let missing = refusal(&RootFailure::Io(io::ErrorKind::NotFound.into()));
        assert_eq!(
            (missing.code, missing.msg.as_str()),
            ("unavailable", NOT_SET_UP)
        );
    }
}
