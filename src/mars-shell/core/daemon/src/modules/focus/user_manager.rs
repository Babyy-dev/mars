use zbus::Connection;
use zbus::Proxy;
use zbus::zvariant::OwnedObjectPath;
use zbus::zvariant::Value;

use crate::util::objmgr;

const SERVICE: &str = "org.freedesktop.systemd1";
const PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const WORK_SLICE: &str = "app.slice";
const FAIL_IF_TAKEN: &str = "fail";
const LASTS_UNTIL_REBOOT: bool = true;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Boost {
    On,
    Off,
}

impl Boost {
    pub(super) const CPU_WEIGHT: u64 = 500;
    pub(super) const KEPT_IN_MEMORY: u64 = 2 << 30;
    const WEIGHT_NOT_SET: u64 = u64::MAX;
    const NOTHING_KEPT: u64 = 0;

    fn properties(self) -> Vec<(&'static str, Value<'static>)> {
        let (weight, kept) = match self {
            Boost::On => (Boost::CPU_WEIGHT, Boost::KEPT_IN_MEMORY),
            Boost::Off => (Boost::WEIGHT_NOT_SET, Boost::NOTHING_KEPT),
        };
        vec![
            ("CPUWeight", Value::from(weight)),
            ("MemoryLow", Value::from(kept)),
        ]
    }
}

pub(super) struct UserManager {
    proxy: Proxy<'static>,
}

impl UserManager {
    pub(super) async fn connect() -> zbus::Result<UserManager> {
        let connection = Connection::session().await?;
        let proxy = objmgr::plain(&connection, SERVICE, PATH, MANAGER).await?;
        Ok(UserManager { proxy })
    }

    pub(super) async fn set_boost(&self, unit: &str, boost: Boost) -> zbus::Result<()> {
        let properties = boost.properties();
        self.proxy
            .call::<_, _, ()>("SetUnitProperties", &(unit, LASTS_UNTIL_REBOOT, properties))
            .await
    }

    pub(super) async fn start_work_scope(&self, name: &str, pids: &[u32]) -> zbus::Result<()> {
        let properties = vec![
            ("Slice", Value::from(WORK_SLICE)),
            ("PIDs", Value::from(pids.to_vec())),
        ];
        let no_auxiliary_units: Vec<(&str, Vec<(&str, Value)>)> = Vec::new();
        let body = (name, FAIL_IF_TAKEN, properties, no_auxiliary_units);
        self.proxy
            .call::<_, _, OwnedObjectPath>("StartTransientUnit", &body)
            .await?;
        Ok(())
    }
}
