use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use futures_lite::Stream;
use futures_lite::StreamExt;
use serde::Serialize;
use zbus::Connection;
use zbus::Message;
use zbus::fdo::PropertiesChanged;
use zbus::fdo::PropertiesProxy;
use zbus::names::InterfaceName;
use zbus::proxy::CacheProperties;
use zbus::zvariant::DynamicType;
use zbus::zvariant::OwnedObjectPath;

const SYSTEMD: &str = "org.freedesktop.systemd1";
const MANAGER_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT: &str = "org.freedesktop.systemd1.Unit";
const SERVICE: &str = "org.freedesktop.systemd1.Service";
const REPLACE: &str = "replace";
const FAIL: &str = "fail";
const DESTRUCTIVE: &str = "org.freedesktop.systemd1.TransactionIsDestructive";
const ALREADY_SUBSCRIBED: &str = "org.freedesktop.systemd1.AlreadySubscribed";
const RUNNING: [&str; 2] = ["active", "activating"];
const STOPPED: [&str; 2] = ["inactive", "failed"];
const MAIN_PROCESS: &str = "main";
const ACTIVE_STATE: &str = "ActiveState";
const MAIN_EXIT_CODE: &str = "ExecMainCode";
const MAIN_EXIT_STATUS: &str = "ExecMainStatus";
const MAIN_STARTED: &str = "ExecMainStartTimestamp";
const CLD_EXITED: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MainExit {
    pub(crate) status: i32,
    pub(crate) started: SystemTime,
}

#[derive(Clone)]
pub(crate) struct Systemd {
    system: Connection,
}

impl Systemd {
    pub(crate) fn new(system: Connection) -> Self {
        Self { system }
    }

    pub(crate) async fn start(&self, unit: &str) -> zbus::Result<()> {
        self.manage("StartUnit", unit, REPLACE).await
    }

    pub(crate) async fn start_without_cancelling_jobs(&self, unit: &str) -> zbus::Result<()> {
        self.manage("StartUnit", unit, FAIL).await
    }

    pub(crate) async fn stop(&self, unit: &str) -> zbus::Result<()> {
        self.manage("StopUnit", unit, REPLACE).await
    }

    pub(crate) async fn signal_main_process(&self, unit: &str, signal: i32) -> zbus::Result<()> {
        self.call_manager("KillUnit", &(unit, MAIN_PROCESS, signal))
            .await?;
        Ok(())
    }

    pub(crate) async fn is_up(&self, unit: &str) -> bool {
        let Ok(properties) = self.unit_properties("GetUnit", unit).await else {
            return false;
        };
        properties
            .get(InterfaceName::from_static_str_unchecked(UNIT), ACTIVE_STATE)
            .await
            .ok()
            .and_then(|state| String::try_from(state).ok())
            .is_some_and(|state| RUNNING.contains(&state.as_str()))
    }

    pub(crate) async fn keep_loaded(&self, unit: &str) -> zbus::Result<()> {
        let path = self.unit_path("LoadUnit", unit).await?;
        self.system
            .call_method(Some(SYSTEMD), path.as_str(), Some(UNIT), "Ref", &())
            .await?;
        Ok(())
    }

    pub(crate) async fn last_exit(&self, unit: &str) -> zbus::Result<Option<MainExit>> {
        let properties = self.unit_properties("GetUnit", unit).await?;
        let state: String = properties
            .get(InterfaceName::from_static_str_unchecked(UNIT), ACTIVE_STATE)
            .await?
            .try_into()?;
        if !STOPPED.contains(&state.as_str()) {
            return Ok(None);
        }
        let service = InterfaceName::from_static_str_unchecked(SERVICE);
        let code: i32 = properties
            .get(service.clone(), MAIN_EXIT_CODE)
            .await?
            .try_into()?;
        let status: i32 = properties
            .get(service.clone(), MAIN_EXIT_STATUS)
            .await?
            .try_into()?;
        let started_micros: u64 = properties.get(service, MAIN_STARTED).await?.try_into()?;
        Ok(
            (code == CLD_EXITED && started_micros > 0).then(|| MainExit {
                status,
                started: UNIX_EPOCH + Duration::from_micros(started_micros),
            }),
        )
    }

    pub(crate) async fn subscribe(&self) -> zbus::Result<()> {
        match self.call_manager("Subscribe", &()).await {
            Err(error) if !is_named(&error, ALREADY_SUBSCRIBED) => Err(error),
            _ => Ok(()),
        }
    }

    pub(crate) async fn stops(
        &self,
        unit: &str,
    ) -> zbus::Result<impl Stream<Item = ()> + Unpin + Send + use<>> {
        let changes = self
            .unit_properties("LoadUnit", unit)
            .await?
            .receive_properties_changed()
            .await?;
        Ok(changes.filter_map(|signal| stopped(&signal).then_some(())))
    }

    async fn manage(&self, method: &str, unit: &str, mode: &str) -> zbus::Result<()> {
        let _job: OwnedObjectPath = self
            .call_manager(method, &(unit, mode))
            .await?
            .body()
            .deserialize()?;
        Ok(())
    }

    async fn unit_path(&self, method: &str, unit: &str) -> zbus::Result<OwnedObjectPath> {
        self.call_manager(method, &(unit,))
            .await?
            .body()
            .deserialize()
    }

    async fn unit_properties(
        &self,
        method: &str,
        unit: &str,
    ) -> zbus::Result<PropertiesProxy<'static>> {
        let path = self.unit_path(method, unit).await?;
        PropertiesProxy::builder(&self.system)
            .destination(SYSTEMD)?
            .path(path)?
            .cache_properties(CacheProperties::No)
            .build()
            .await
    }

    async fn call_manager<B>(&self, method: &str, body: &B) -> zbus::Result<Message>
    where
        B: Serialize + DynamicType,
    {
        self.system
            .call_method(Some(SYSTEMD), MANAGER_PATH, Some(MANAGER), method, body)
            .await
    }
}

pub(crate) fn would_cancel_a_queued_job(error: &zbus::Error) -> bool {
    is_named(error, DESTRUCTIVE)
}

fn is_named(error: &zbus::Error, wanted: &str) -> bool {
    matches!(error, zbus::Error::MethodError(name, _, _) if name.as_str() == wanted)
}

fn stopped(signal: &PropertiesChanged) -> bool {
    let Ok(args) = signal.args() else {
        return false;
    };
    args.interface_name() == UNIT
        && args
            .changed_properties()
            .get(ACTIVE_STATE)
            .and_then(|state| <&str>::try_from(state).ok())
            .is_some_and(|state| STOPPED.contains(&state))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use zbus::zvariant::Value;

    use super::*;

    fn change(interface: &str, state: &str) -> PropertiesChanged {
        let changed = HashMap::from([(ACTIVE_STATE, Value::from(state))]);
        let message = Message::signal(
            "/org/freedesktop/systemd1/unit/mars_2dhotspot_40alice_2eservice",
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
        )
        .expect("a signal header")
        .build(&(interface, changed, Vec::<&str>::new()))
        .expect("a PropertiesChanged body");
        PropertiesChanged::from_message(message).expect("a PropertiesChanged signal")
    }

    #[test]
    fn a_unit_that_went_inactive_or_failed_has_stopped() {
        assert!(stopped(&change(UNIT, "inactive")));
        assert!(stopped(&change(UNIT, "failed")));
    }

    #[test]
    fn a_unit_on_its_way_or_another_interface_has_not() {
        assert!(!stopped(&change(UNIT, "deactivating")));
        assert!(!stopped(&change(UNIT, "active")));
        assert!(!stopped(&change(
            "org.freedesktop.systemd1.Service",
            "inactive"
        )));
    }
}
