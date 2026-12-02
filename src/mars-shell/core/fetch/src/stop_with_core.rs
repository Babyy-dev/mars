use std::os::unix::process::CommandExt;
use std::process::Command;

use rustix::io::Errno;
use rustix::process::Signal;

pub fn stop_with_core(command: &mut Command) {
    let core = rustix::process::getpid();
    // SAFETY: between fork and exec it only calls prctl and getppid, which are async-signal-safe.
    unsafe {
        command.pre_exec(move || {
            rustix::process::set_parent_process_death_signal(Some(Signal::TERM))?;
            if rustix::process::getppid() != Some(core) {
                return Err(Errno::SRCH.into());
            }
            Ok(())
        });
    }
}
