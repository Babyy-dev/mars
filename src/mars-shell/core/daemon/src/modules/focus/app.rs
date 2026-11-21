use std::path::Path;
use std::path::PathBuf;

const UNIFIED_HIERARCHY: &str = "0::";
const APPS_SLICE: &str = "app.slice";
const USER_MANAGER_START: &str = "user@";
pub(super) const SCOPE: &str = "scope";
pub(super) const SLICE: &str = "slice";
const WORK: &str = "-work-";

#[must_use]
pub(super) fn is_unit_of_type(name: &str, unit_type: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, suffix)| suffix == unit_type)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct App {
    pub scope: String,
    pub slices: Vec<String>,
    pub cgroup: PathBuf,
}

impl App {
    #[must_use]
    pub(super) fn of_cgroup_file(cgroup_root: &Path, contents: &str) -> Option<App> {
        let path = contents
            .lines()
            .find_map(|line| line.strip_prefix(UNIFIED_HIERARCHY))?;
        let names: Vec<&str> = path.split('/').filter(|name| !name.is_empty()).collect();
        let user_manager = names
            .iter()
            .position(|name| name.starts_with(USER_MANAGER_START))?;
        let (apps_slice, below) = names[user_manager + 1..].split_first()?;
        let (scope, slices) = below.split_last()?;
        let an_app = *apps_slice == APPS_SLICE
            && is_unit_of_type(scope, SCOPE)
            && slices.iter().all(|slice| is_unit_of_type(slice, SLICE));
        an_app.then(|| App {
            scope: (*scope).to_string(),
            slices: slices.iter().map(|slice| (*slice).to_string()).collect(),
            cgroup: cgroup_root.join(path.trim_start_matches('/')),
        })
    }

    pub(super) fn units(&self) -> impl Iterator<Item = &str> {
        self.slices
            .iter()
            .map(String::as_str)
            .chain([self.scope.as_str()])
    }

    #[must_use]
    pub(super) fn work_scope(&self, first_pid: u32) -> String {
        let name = self.scope.strip_suffix(".scope").unwrap_or(&self.scope);
        let app = name.split_once(WORK).map_or(name, |(app, _)| app);
        format!("{app}{WORK}{first_pid}.scope")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "/user.slice/user-1000.slice/user@1000.service";

    fn app_of(path: &str) -> Option<App> {
        App::of_cgroup_file(Path::new("/cg"), &format!("0::{USER}{path}\n"))
    }

    #[test]
    fn a_graphical_app_is_its_scope_and_the_slices_above_it() {
        let app = app_of("/app.slice/app-graphical.slice/app-Hyprland-zen-17.scope").unwrap();
        assert_eq!(app.scope, "app-Hyprland-zen-17.scope");
        assert_eq!(app.slices, ["app-graphical.slice"]);
        assert_eq!(
            app.cgroup,
            Path::new("/cg")
                .join(&USER[1..])
                .join("app.slice/app-graphical.slice/app-Hyprland-zen-17.scope")
        );
        let units: Vec<&str> = app.units().collect();
        assert_eq!(units, ["app-graphical.slice", "app-Hyprland-zen-17.scope"]);
        assert_eq!(app.work_scope(40), "app-Hyprland-zen-17-work-40.scope");
        let work = app_of("/app.slice/app-Hyprland-zen-17-work-40.scope").unwrap();
        assert_eq!(work.work_scope(52), "app-Hyprland-zen-17-work-52.scope");
    }

    #[test]
    fn a_scope_right_in_the_apps_slice_has_no_slices_of_its_own() {
        let app = app_of("/app.slice/app-com.microsoft.VSCode-2498.scope").unwrap();
        assert!(app.slices.is_empty());
    }

    #[test]
    fn services_and_the_session_are_never_apps() {
        assert_eq!(app_of("/app.slice/mars-ui.service"), None);
        assert_eq!(
            app_of("/session.slice/wayland-wm@hyprland.desktop.service"),
            None
        );
        assert_eq!(app_of("/background.slice/run-p1-i2.scope"), None);
        assert_eq!(app_of("/app.slice"), None);
        assert_eq!(
            App::of_cgroup_file(Path::new("/cg"), "0::/init.scope\n"),
            None
        );
    }
}
