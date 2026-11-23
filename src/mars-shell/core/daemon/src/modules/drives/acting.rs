use std::collections::HashMap;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use zbus::Connection;
use zbus::zvariant::{Type, Value as Variant};

use super::holders;
use super::udisks::{self, DRIVE, ENCRYPTED, FILESYSTEM, UDISKS, UDISKS_ROOT};
use crate::mailbox::CmdError;
use crate::util::objmgr::{self, Objects};

pub(super) const BUSY: &str = "busy";
const LOCKED: &str = "locked";
const FAILED: &str = "failed";
const DEVICE_BUSY: &str = "org.freedesktop.UDisks2.Error.DeviceBusy";
const NOT_AUTHORIZED: &str = "org.freedesktop.UDisks2.Error.NotAuthorized";
const NOT_RUNNING: &[&str] = &[
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.NameHasNoOwner",
];
const NO_USER_INTERACTION: &str = "auth.no_user_interaction";

#[derive(Clone, Copy, Debug)]
pub(super) enum Verb {
    Mount,
    Unmount,
    Eject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asking {
    Allowed,
    Never,
}

fn refusal(error: zbus::Error) -> CmdError {
    let zbus::Error::MethodError(name, message, _) = error else {
        return CmdError::new(FAILED, error.to_string());
    };
    let text = message.unwrap_or_else(|| name.to_string());
    match name.as_str() {
        DEVICE_BUSY => CmdError::new(BUSY, text),
        denied if denied.starts_with(NOT_AUTHORIZED) => CmdError::denied(text),
        absent if NOT_RUNNING.contains(&absent) => CmdError::unavailable(text),
        _ => CmdError::new(FAILED, text),
    }
}

struct Udisks {
    connection: Connection,
    asking: Asking,
}

impl Udisks {
    fn options(&self) -> HashMap<&'static str, Variant<'static>> {
        let mut options = HashMap::new();
        if self.asking == Asking::Never {
            options.insert(NO_USER_INTERACTION, Variant::from(true));
        }
        options
    }

    async fn call<R: DeserializeOwned + Type>(
        &self,
        path: &str,
        interface: &str,
        method: &str,
    ) -> Result<R, CmdError> {
        let proxy = objmgr::plain(&self.connection, UDISKS, path, interface)
            .await
            .map_err(refusal)?;
        proxy
            .call(method, &(self.options(),))
            .await
            .map_err(refusal)
    }

    async fn release(&self, objects: &Objects, blocks: &[String]) -> Result<(), CmdError> {
        for block in blocks {
            let Err(refused) = self.call::<()>(block, FILESYSTEM, "Unmount").await else {
                continue;
            };
            if refused.code != BUSY {
                return Err(refused);
            }
            let mounts = mounts_of(objects, blocks);
            let apps = tokio::task::spawn_blocking(move || holders::apps_using(&mounts))
                .await
                .unwrap_or_else(|panicked| {
                    log::warn!("drives: the process scan failed: {panicked}");
                    Vec::new()
                });
            return Err(refused.with_detail(json!({"apps": apps})));
        }
        Ok(())
    }

    async fn remove(&self, objects: &Objects, block: &str) -> Result<(), CmdError> {
        let Some(removal) = udisks::removal(objects, block) else {
            return Err(CmdError::not_found(format!("{block} has no drive")));
        };
        self.release(objects, &removal.unmount).await?;
        for encrypted in &removal.lock {
            self.call::<()>(encrypted, ENCRYPTED, "Lock").await?;
        }
        if removal.eject {
            self.call::<()>(&removal.drive, DRIVE, "Eject").await?;
        }
        if removal.power_off {
            self.call::<()>(&removal.drive, DRIVE, "PowerOff").await?;
        }
        Ok(())
    }
}

fn mounts_of(objects: &Objects, blocks: &[String]) -> Vec<PathBuf> {
    blocks
        .iter()
        .filter_map(|block| objects.get(block))
        .flat_map(udisks::mount_points)
        .map(PathBuf::from)
        .collect()
}

pub(super) async fn act(verb: Verb, id: &str, asking: Asking) -> Result<Value, CmdError> {
    let Some(block) = udisks::block_path(id) else {
        return Err(CmdError::bad_request(format!("{id:?} is not a drive id")));
    };
    let connection = objmgr::system_bus()
        .await
        .map_err(|error| CmdError::unavailable(format!("system bus: {error}")))?;
    let objects = objmgr::managed_objects(&connection, UDISKS, UDISKS_ROOT)
        .await
        .map_err(refusal)?;
    let Some(interfaces) = objects.get(&block) else {
        return Err(CmdError::not_found(format!("no drive {id}")));
    };
    if !interfaces.contains_key(FILESYSTEM) {
        return Err(if interfaces.contains_key(ENCRYPTED) {
            CmdError::new(LOCKED, format!("{id} is locked"))
        } else {
            CmdError::not_found(format!("{id} has no file system"))
        });
    }
    let udisks = Udisks { connection, asking };
    match verb {
        Verb::Mount => {
            let path: String = udisks.call(&block, FILESYSTEM, "Mount").await?;
            Ok(json!({"path": path}))
        }
        Verb::Unmount => {
            udisks.release(&objects, &[block]).await?;
            Ok(json!({}))
        }
        Verb::Eject => {
            udisks.remove(&objects, &block).await?;
            Ok(json!({}))
        }
    }
}
