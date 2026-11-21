use std::fs;
use std::path::Path;
use std::path::PathBuf;

use super::app::App;

const DELETED_MARK: &str = " (deleted)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Window {
    pub app: App,
    executable: PathBuf,
}

impl Window {
    #[must_use]
    pub(super) fn of_process(proc: &Path, cgroup_root: &Path, pid: u32) -> Option<Window> {
        let process = proc.join(pid.to_string());
        let cgroup_file = fs::read_to_string(process.join("cgroup")).ok()?;
        Some(Window {
            app: App::of_cgroup_file(cgroup_root, &cgroup_file)?,
            executable: executable_of(&process)?,
        })
    }

    #[must_use]
    pub(super) fn other_programs_in_its_app(&self, proc: &Path) -> Vec<u32> {
        let Ok(members) = fs::read_to_string(self.app.cgroup.join("cgroup.procs")) else {
            return Vec::new();
        };
        members
            .lines()
            .filter_map(|line| line.parse::<u32>().ok())
            .filter(|pid| {
                executable_of(&proc.join(pid.to_string()))
                    .is_some_and(|executable| executable != self.executable)
            })
            .collect()
    }
}

fn executable_of(process: &Path) -> Option<PathBuf> {
    let link = fs::read_link(process.join("exe")).ok()?;
    let text = link.to_str()?;
    Some(PathBuf::from(
        text.strip_suffix(DELETED_MARK).unwrap_or(text),
    ))
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::os::unix::fs::symlink;
    use std::process;

    use super::*;

    struct FakeSystem {
        root: PathBuf,
    }

    impl FakeSystem {
        fn new(name: &str) -> FakeSystem {
            let root = env::temp_dir().join(format!("mars-core-focus-{}-{name}", process::id()));
            if root.exists() {
                fs::remove_dir_all(&root).unwrap();
            }
            FakeSystem { root }
        }

        fn proc(&self) -> PathBuf {
            self.root.join("proc")
        }

        fn cgroups(&self) -> PathBuf {
            self.root.join("cgroup")
        }

        fn add(&self, pid: u32, executable: &str, unit: &str) {
            let process = self.proc().join(pid.to_string());
            fs::create_dir_all(&process).unwrap();
            symlink(executable, process.join("exe")).unwrap();
            let path = format!("/user.slice/user@1000.service/{unit}");
            fs::write(process.join("cgroup"), format!("0::{path}\n")).unwrap();
            let cgroup = self.cgroups().join(&path[1..]);
            fs::create_dir_all(&cgroup).unwrap();
            let members = cgroup.join("cgroup.procs");
            let before = fs::read_to_string(&members).unwrap_or_default();
            fs::write(members, format!("{before}{pid}\n")).unwrap();
        }

        fn window(&self, pid: u32) -> Option<Window> {
            Window::of_process(&self.proc(), &self.cgroups(), pid)
        }
    }

    impl Drop for FakeSystem {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    #[test]
    fn programs_the_app_started_from_other_executables_are_found() {
        let system = FakeSystem::new("strays");
        let terminal = "app.slice/app-graphical.slice/app-Hyprland-ghostty-1.scope";
        system.add(100, "/usr/bin/ghostty", terminal);
        system.add(101, "/usr/bin/zsh", terminal);
        system.add(102, "/usr/bin/ghostty (deleted)", terminal);
        system.add(103, "/usr/bin/cargo", terminal);
        let window = system.window(100).unwrap();
        assert_eq!(window.app.scope, "app-Hyprland-ghostty-1.scope");
        assert_eq!(window.other_programs_in_its_app(&system.proc()), [101, 103]);
    }

    #[test]
    fn a_window_outside_the_apps_slice_or_gone_is_no_app() {
        let system = FakeSystem::new("outside");
        system.add(200, "/usr/bin/zen", "session.slice/wayland-wm.service");
        assert_eq!(system.window(200), None);
        assert_eq!(system.window(201), None);
    }
}
