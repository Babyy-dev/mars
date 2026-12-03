use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::path::PathBuf;

use zbus::Connection;
use zbus::Proxy;
use zbus::zvariant::OwnedObjectPath;

use crate::util::objmgr;
use crate::util::xdg;

const SERVICE: &str = "org.freedesktop.systemd1";
const PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const REPLACE: &str = "replace";
const EVERY_PROCESS: &str = "all";
const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;
const PERSISTENT: bool = false;
const REPLACE_LINKS: bool = true;
const UNIT_FILES: &str = "systemd/user";
const UNLINKED: &str = "unlink";

type UnitChange = (String, String, String);
type ListedUnit = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

struct LinkedUnitFiles {
    targets: HashMap<PathBuf, PathBuf>,
}

impl LinkedUnitFiles {
    fn in_folder(folder: &Path) -> LinkedUnitFiles {
        let targets = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let link = entry.path();
                let target = fs::read_link(&link).ok()?;
                (target.file_name() == link.file_name()).then_some((link, target))
            })
            .collect();
        LinkedUnitFiles { targets }
    }

    fn put_back(&self, changes: &[UnitChange]) -> io::Result<()> {
        for (kind, path, _) in changes {
            let link = Path::new(path);
            if let Some(target) = self.targets.get(link).filter(|_| kind == UNLINKED) {
                symlink(target, link)?;
            }
        }
        Ok(())
    }
}

pub(super) struct UserUnits {
    proxy: Proxy<'static>,
}

impl UserUnits {
    pub(super) async fn connect() -> zbus::Result<UserUnits> {
        let connection = Connection::session().await?;
        let proxy = objmgr::plain(&connection, SERVICE, PATH, MANAGER).await?;
        Ok(UserUnits { proxy })
    }

    pub(super) async fn enable_now(&self, units: &[String]) -> zbus::Result<()> {
        if !units.is_empty() {
            self.proxy
                .call::<_, _, (bool, Vec<UnitChange>)>(
                    "EnableUnitFiles",
                    &(units, PERSISTENT, REPLACE_LINKS),
                )
                .await?;
        }
        for unit in units {
            self.job("StartUnit", unit).await?;
        }
        Ok(())
    }

    pub(super) async fn disable_now(&self, units: &[String]) -> zbus::Result<()> {
        if !units.is_empty() {
            let linked = LinkedUnitFiles::in_folder(&xdg::config().join(UNIT_FILES));
            let changes: Vec<UnitChange> = self
                .proxy
                .call("DisableUnitFiles", &(units, PERSISTENT))
                .await?;
            linked.put_back(&changes)?;
        }
        for unit in units {
            self.stop(unit).await?;
        }
        Ok(())
    }

    pub(super) async fn stop(&self, unit: &str) -> zbus::Result<()> {
        self.job("StopUnit", unit).await
    }

    pub(super) async fn restart(&self, unit: &str) -> zbus::Result<()> {
        self.job("RestartUnit", unit).await
    }

    pub(super) async fn terminate(&self, unit: &str) -> zbus::Result<()> {
        self.signal_every_process(unit, SIGTERM).await
    }

    pub(super) async fn kill(&self, unit: &str) -> zbus::Result<()> {
        self.signal_every_process(unit, SIGKILL).await
    }

    pub(super) async fn loaded_matching(&self, pattern: &str) -> zbus::Result<Vec<String>> {
        let any_state: Vec<&str> = Vec::new();
        let units: Vec<ListedUnit> = self
            .proxy
            .call("ListUnitsByPatterns", &(any_state, [pattern]))
            .await?;
        Ok(units.into_iter().map(|unit| unit.0).collect())
    }

    async fn signal_every_process(&self, unit: &str, signal: i32) -> zbus::Result<()> {
        self.proxy
            .call::<_, _, ()>("KillUnit", &(unit, EVERY_PROCESS, signal))
            .await
    }

    async fn job(&self, method: &str, unit: &str) -> zbus::Result<()> {
        self.proxy
            .call::<_, _, OwnedObjectPath>(method, &(unit, REPLACE))
            .await
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process;

    use super::*;

    #[test]
    fn a_unit_file_that_is_a_link_comes_back_after_a_disable_and_an_alias_does_not() {
        let folder = env::temp_dir().join(format!("activity-unit-links-{}", process::id()));
        drop(fs::remove_dir_all(&folder));
        let wanted = folder.join("default.target.wants");
        fs::create_dir_all(&wanted).unwrap();
        let unit = folder.join("clipboard.service");
        let alias = folder.join("history.service");
        let enabled = wanted.join("clipboard.service");
        let elsewhere = Path::new("../dotfiles/clipboard.service");
        symlink(elsewhere, &unit).unwrap();
        symlink("clipboard.service", &alias).unwrap();
        symlink(elsewhere, &enabled).unwrap();
        let linked = LinkedUnitFiles::in_folder(&folder);
        let changes: Vec<UnitChange> = [&unit, &alias, &enabled]
            .into_iter()
            .map(|gone| {
                fs::remove_file(gone).unwrap();
                (
                    UNLINKED.to_string(),
                    gone.to_string_lossy().to_string(),
                    String::new(),
                )
            })
            .collect();
        linked.put_back(&changes).unwrap();
        let back = fs::read_link(&unit);
        let alias_back = alias.symlink_metadata().is_ok();
        let enabled_back = enabled.symlink_metadata().is_ok();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(back.unwrap(), elsewhere);
        assert!(!alias_back);
        assert!(!enabled_back);
    }
}
