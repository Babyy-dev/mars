use std::io;
use std::path::Path;
use std::process::Stdio;

use rustix::process::Signal;
use rustix::process::set_parent_process_death_signal;
use serde_json::Value;
use tokio::process::Command;

const PIPEWIRE_DIR: &str = "PIPEWIRE_RUNTIME_DIR";
const PIPEWIRE_REMOTE: &str = "PIPEWIRE_REMOTE";

pub(crate) fn command(program: &str, pipewire_dir: Option<&Path>) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null()).stdout(Stdio::null());
    if let Some(dir) = pipewire_dir {
        command.env(PIPEWIRE_DIR, dir).env_remove(PIPEWIRE_REMOTE);
    }
    command
}

pub(crate) fn dies_with_parent(command: &mut Command) {
    // SAFETY: the closure runs in the forked child before exec and only makes one prctl
    // call, which is async-signal-safe; it touches no memory of the parent.
    unsafe {
        command.pre_exec(|| {
            set_parent_process_death_signal(Some(Signal::TERM)).map_err(io::Error::from)
        });
    }
}

pub(crate) async fn dump(pipewire_dir: Option<&Path>) -> io::Result<Vec<Value>> {
    let output = command("pw-dump", pipewire_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await?;
    serde_json::from_slice(&output.stdout)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

pub(crate) async fn metadata(arguments: &[&str], pipewire_dir: Option<&Path>) -> io::Result<()> {
    let status = command("pw-metadata", pipewire_dir)
        .args(["-n", "default"])
        .args(arguments)
        .status()
        .await?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("pw-metadata ended with {status}")))
    }
}

pub(crate) fn node<'a>(objects: &'a [Value], name: &str) -> Option<&'a Value> {
    objects.iter().find(|object| {
        object["type"] == "PipeWire:Interface:Node" && object["info"]["props"]["node.name"] == name
    })
}
