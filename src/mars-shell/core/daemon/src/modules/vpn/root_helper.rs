use std::ffi::OsStr;
use std::process::{Command, Stdio};

use super::error::VpnError;
use super::model::Paths;

const PKEXEC_DISMISSED: [i32; 2] = [126, 127];
const HELPER_PREFIX: &str = "vpn-helper: ";
pub(super) const ADDING_FAILED: &str = "Adding failed";
pub(super) const REMOVING_FAILED: &str = "Removing failed";

pub(super) fn installed(paths: &Paths) -> Result<(), VpnError> {
    if paths.helper.exists() {
        Ok(())
    } else {
        Err(VpnError::NoHelper)
    }
}

pub(super) fn run<A: AsRef<OsStr>>(
    paths: &Paths,
    args: &[A],
    failed: &str,
) -> Result<(), VpnError> {
    let out = Command::new("pkexec")
        .arg(&paths.helper)
        .args(args)
        .stdin(Stdio::null())
        .output()?;
    match out.status.code() {
        Some(0) => Ok(()),
        Some(code) if PKEXEC_DISMISSED.contains(&code) => Err(VpnError::Cancelled),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            let said = err.trim();
            let said = said.strip_prefix(HELPER_PREFIX).unwrap_or(said);
            Err(VpnError::Refused(if said.is_empty() {
                failed.to_string()
            } else {
                said.to_string()
            }))
        }
    }
}
