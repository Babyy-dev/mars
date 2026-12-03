use zbus::Connection;
use zbus::Proxy;
use zbus::zvariant::OwnedObjectPath;

use crate::util::objmgr;

const SERVICE: &str = "org.freedesktop.systemd1";
const PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const REPLACE: &str = "replace";
const EVERY_PROCESS: &str = "all";
const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;
const PERSISTENT: bool = false;
const REPLACE_LINKS: bool = true;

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
            self.proxy
                .call::<_, _, Vec<UnitChange>>("DisableUnitFiles", &(units, PERSISTENT))
                .await?;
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
