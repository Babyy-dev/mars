use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process;
use std::time::{Duration, Instant};

const SCAN_BUDGET: Duration = Duration::from_millis(200);
const PROC: &str = "/proc";

fn holds_a_path_under(pid_dir: &Path, mounts: &[PathBuf]) -> bool {
    let under = |target: &Path| mounts.iter().any(|mount| target.starts_with(mount));
    if fs::read_link(pid_dir.join("cwd")).is_ok_and(|cwd| under(&cwd)) {
        return true;
    }
    let Ok(fds) = fs::read_dir(pid_dir.join("fd")) else {
        return false;
    };
    fds.flatten()
        .filter_map(|fd| fs::read_link(fd.path()).ok())
        .any(|target| under(&target))
}

#[must_use]
pub(super) fn apps_using(mounts: &[PathBuf]) -> Vec<String> {
    let deadline = Instant::now() + SCAN_BUDGET;
    let uid = rustix::process::getuid().as_raw();
    let own_pid = process::id().to_string();
    let Ok(processes) = fs::read_dir(PROC) else {
        return Vec::new();
    };
    let mut apps = BTreeSet::new();
    for found in processes.flatten() {
        if Instant::now() >= deadline {
            break;
        }
        let name = found.file_name();
        let Some(pid) = name.to_str() else { continue };
        if pid == own_pid || !pid.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let pid_dir = found.path();
        if !fs::metadata(&pid_dir).is_ok_and(|meta| meta.uid() == uid) {
            continue;
        }
        if holds_a_path_under(&pid_dir, mounts)
            && let Ok(command) = fs::read_to_string(pid_dir.join("comm"))
        {
            apps.insert(command.trim().to_string());
        }
    }
    apps.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn names_a_process_working_inside_the_mount() {
        let mount = std::env::temp_dir().join(format!("mars-drives-holders-{}", process::id()));
        fs::create_dir_all(&mount).unwrap();
        let mut sleeper = Command::new("sleep")
            .arg("5")
            .current_dir(&mount)
            .spawn()
            .unwrap();
        let apps = apps_using(std::slice::from_ref(&mount));
        sleeper.kill().unwrap();
        sleeper.wait().unwrap();
        fs::remove_dir(&mount).unwrap();
        assert_eq!(apps, ["sleep"]);
        assert!(apps_using(&[PathBuf::from("/nonexistent-mount")]).is_empty());
    }
}
