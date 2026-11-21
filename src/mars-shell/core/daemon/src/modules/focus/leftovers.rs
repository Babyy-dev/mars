use std::fs;
use std::path::Path;
use std::path::PathBuf;

use super::app;
use super::user_manager::Boost;

pub(super) const CGROUP_ROOT: &str = "/sys/fs/cgroup";

#[must_use]
pub(super) fn apps_slice() -> PathBuf {
    let uid = rustix::process::getuid().as_raw();
    Path::new(CGROUP_ROOT).join(format!(
        "user.slice/user-{uid}.slice/user@{uid}.service/app.slice"
    ))
}

#[must_use]
pub(super) fn boosted_units_under(slice: &Path) -> Vec<String> {
    let Ok(children) = fs::read_dir(slice) else {
        return Vec::new();
    };
    let mut boosted = Vec::new();
    for child in children.flatten() {
        let Ok(name) = child.file_name().into_string() else {
            continue;
        };
        let a_slice = app::is_unit_of_type(&name, app::SLICE);
        if !a_slice && !app::is_unit_of_type(&name, app::SCOPE) {
            continue;
        }
        let weight = fs::read_to_string(child.path().join("cpu.weight")).unwrap_or_default();
        if weight.trim().parse() == Ok(Boost::CPU_WEIGHT) {
            boosted.push(name.clone());
        }
        if a_slice {
            boosted.extend(boosted_units_under(&child.path()));
        }
    }
    boosted
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process;

    use super::*;

    #[test]
    fn boosted_slices_and_scopes_at_any_depth_are_found() {
        let root = env::temp_dir().join(format!("mars-core-focus-{}-leftovers", process::id()));
        let units = [
            ("app-graphical.slice", "500"),
            ("app-graphical.slice/app-Hyprland-zen-1.scope", "500"),
            ("app-graphical.slice/app-Hyprland-code-2.scope", "100"),
            ("mars-ui.service", "500"),
            ("app-work-3.scope", "500"),
        ];
        for (path, weight) in units {
            fs::create_dir_all(root.join(path)).unwrap();
            fs::write(root.join(path).join("cpu.weight"), format!("{weight}\n")).unwrap();
        }
        let mut found = boosted_units_under(&root);
        found.sort();
        assert_eq!(
            found,
            [
                "app-Hyprland-zen-1.scope",
                "app-graphical.slice",
                "app-work-3.scope"
            ]
        );
        fs::remove_dir_all(root).unwrap();
    }
}
