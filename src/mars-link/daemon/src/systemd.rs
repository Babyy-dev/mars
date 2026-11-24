use zbus::Connection;
use zbus::zvariant::OwnedObjectPath;

const SYSTEMD: &str = "org.freedesktop.systemd1";
const MANAGER_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT: &str = "org.freedesktop.systemd1.Unit";
const REPLACE: &str = "replace";
const MAIN_PROCESS: &str = "main";

#[derive(Clone)]
pub(crate) struct Systemd {
    system: Connection,
}

impl Systemd {
    pub(crate) fn new(system: Connection) -> Self {
        Self { system }
    }

    pub(crate) async fn start(&self, unit: &str) -> zbus::Result<()> {
        self.manage("StartUnit", unit).await
    }

    pub(crate) async fn stop(&self, unit: &str) -> zbus::Result<()> {
        self.manage("StopUnit", unit).await
    }

    pub(crate) async fn signal_main_process(&self, unit: &str, signal: i32) -> zbus::Result<()> {
        self.system
            .call_method(
                Some(SYSTEMD),
                MANAGER_PATH,
                Some(MANAGER),
                "KillUnit",
                &(unit, MAIN_PROCESS, signal),
            )
            .await?;
        Ok(())
    }

    async fn manage(&self, method: &str, unit: &str) -> zbus::Result<()> {
        let _job: OwnedObjectPath = self
            .system
            .call_method(
                Some(SYSTEMD),
                MANAGER_PATH,
                Some(MANAGER),
                method,
                &(unit, REPLACE),
            )
            .await?
            .body()
            .deserialize()?;
        Ok(())
    }

    pub(crate) async fn is_up(&self, unit: &str) -> bool {
        let Ok(reply) = self
            .system
            .call_method(
                Some(SYSTEMD),
                MANAGER_PATH,
                Some(MANAGER),
                "GetUnit",
                &(unit,),
            )
            .await
        else {
            return false;
        };
        let Ok(path) = reply.body().deserialize::<OwnedObjectPath>() else {
            return false;
        };
        let Ok(proxy) = zbus::Proxy::new(&self.system, SYSTEMD, path, UNIT).await else {
            return false;
        };
        proxy
            .get_property::<String>("ActiveState")
            .await
            .is_ok_and(|state| state == "active" || state == "activating")
    }
}
