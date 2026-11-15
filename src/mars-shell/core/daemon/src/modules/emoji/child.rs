use std::os::unix::process::CommandExt;
use std::process::Command;

use rustix::process::Signal;

pub(super) fn stop_with_core(command: &mut Command) {
    // SAFETY: between fork and exec it only calls prctl, which is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            rustix::process::set_parent_process_death_signal(Some(Signal::TERM)).map_err(Into::into)
        });
    }
}
