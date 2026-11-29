use std::fs;
use std::path::Path;

const KERNEL_RELEASE: &str = "/proc/sys/kernel/osrelease";
const MODULES_FOLDER: &str = "/usr/lib/modules";
const KERNEL_PACKAGE_FILE: &str = "pkgbase";
const RESTART_PACKAGES: &[&str] = &["systemd", "glibc", "mesa", "hyprland", "qt6-base"];
const RESTART_PREFIXES: &[&str] = &["linux-firmware", "nvidia"];
const MICROCODE_SUFFIX: &str = "-ucode";

#[derive(Default)]
pub(crate) struct RestartRule {
    running_kernel: Option<String>,
}

impl RestartRule {
    #[must_use]
    pub(crate) fn of_running_kernel() -> RestartRule {
        let running_kernel = fs::read_to_string(KERNEL_RELEASE)
            .and_then(|release| {
                let modules = Path::new(MODULES_FOLDER).join(release.trim());
                fs::read_to_string(modules.join(KERNEL_PACKAGE_FILE))
            })
            .map(|package| package.trim().to_string())
            .inspect_err(|error| log::info!("no package owns the running kernel: {error}"))
            .ok();
        RestartRule { running_kernel }
    }

    #[must_use]
    pub(crate) fn needs_restart(&self, package: &str) -> bool {
        self.running_kernel.as_deref() == Some(package)
            || RESTART_PACKAGES.contains(&package)
            || RESTART_PREFIXES
                .iter()
                .any(|prefix| package.starts_with(prefix))
            || package.ends_with(MICROCODE_SUFFIX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_running_kernel_and_the_session_core_need_a_restart() {
        let rule = RestartRule {
            running_kernel: Some("linux-zen".to_string()),
        };
        for package in [
            "linux-zen",
            "linux-firmware-intel",
            "intel-ucode",
            "nvidia-utils",
            "systemd",
            "qt6-base",
        ] {
            assert!(rule.needs_restart(package), "{package}");
        }
        for package in [
            "linux",
            "linux-zen-headers",
            "firefox",
            "systemd-libs",
            "qt6-declarative",
        ] {
            assert!(!rule.needs_restart(package), "{package}");
        }
    }
}
