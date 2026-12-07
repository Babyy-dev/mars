use std::fmt::Display;

use super::fprintd;
use crate::mailbox::CmdError;
use crate::util::bus_call::CallError;

const BUSY: &str = "busy";
const FAILED: &str = "failed";
pub(super) const ADDING: &str = "A fingerprint is being added already";
pub(super) const IN_USE: &str = "The reader is in use. Try again in a moment.";
pub(super) const LOCKED: &str = "The screen is locked";
pub(super) const NO_DRIVER: &str = "This reader has no Linux driver yet";
pub(super) const LID_SHUT: &str = "Open the lid to use the fingerprint reader";
pub(super) const NOT_INSTALLED: &str = "The fingerprint service isn't installed yet: run setup.sh.";
pub(super) const NOT_CONNECTED: &str = "The fingerprint reader isn't connected";
pub(super) const NOT_REMOVED: &str = "Not removed: the password wasn't given";
pub(super) const CHANGING: &str = "The fingerprint settings are still changing";
const STOPPED: &str = "Adding the fingerprint was stopped before it began";

#[must_use]
pub(super) fn busy(why: &str) -> CmdError {
    CmdError::new(BUSY, why.to_string())
}

#[must_use]
pub(super) fn stopped() -> CmdError {
    CmdError::canceled(STOPPED.into())
}

#[must_use]
pub(super) fn unavailable(why: &str) -> CmdError {
    CmdError::unavailable(why.to_string())
}

#[must_use]
pub(super) fn failed(error: &dyn Display) -> CmdError {
    CmdError::new(FAILED, error.to_string())
}

#[must_use]
pub(super) fn claim_refused(error: &CallError) -> CmdError {
    if fprintd::is_in_use(error) {
        return busy(IN_USE);
    }
    CmdError::from(error)
}

#[must_use]
pub(super) fn no_bus(error: &zbus::Error) -> CmdError {
    unavailable(&format!(
        "no system bus for the fingerprint service: {error}"
    ))
}
