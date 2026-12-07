use std::process::Command;

#[must_use]
pub(crate) fn running_only(test: &str) -> Command {
    let mut command = Command::new("/proc/self/exe");
    command.args([test, "--exact", "--nocapture", "-q"]);
    command
}
