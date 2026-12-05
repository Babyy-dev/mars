use std::ffi::OsStr;
use std::io::{self, ErrorKind, PipeWriter, Write as _};
use std::panic;
use std::process::{Command, Stdio};
use std::thread;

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
    input: &[u8],
    failed: &str,
) -> Result<(), VpnError> {
    let (helper_input, to_helper) = io::pipe()?;
    let child = Command::new("pkexec")
        .arg(&paths.helper)
        .args(args)
        .stdin(helper_input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (sent, out) = thread::scope(|scope| {
        let sending = scope.spawn(move || send_if_listening(to_helper, input));
        let out = child.wait_with_output();
        let sent = sending
            .join()
            .unwrap_or_else(|panicked| panic::resume_unwind(panicked));
        (sent, out)
    });
    let out = out?;
    sent?;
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

fn send_if_listening(mut to_helper: PipeWriter, input: &[u8]) -> io::Result<()> {
    match to_helper.write_all(input) {
        Err(e) if e.kind() == ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}
