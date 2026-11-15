use std::time::Duration;

use thiserror::Error;
use tokio::time;
use zbus::Connection;
use zbus::proxy::MethodFlags;
use zbus::zvariant::{DynamicType, Value};

use super::objmgr;

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

#[derive(Debug, Error)]
pub(crate) enum CallError {
    #[error("{text}")]
    Remote { name: String, text: String },
    #[error("no answer within {} s", .0.as_secs())]
    TimedOut(Duration),
    #[error("{0}")]
    Bus(zbus::Error),
}

impl CallError {
    #[must_use]
    pub(crate) fn short_name(&self) -> &str {
        match self {
            CallError::Remote { name, .. } => name.rsplit('.').next().unwrap_or_default(),
            CallError::TimedOut(_) | CallError::Bus(_) => "",
        }
    }
}

impl From<zbus::Error> for CallError {
    fn from(error: zbus::Error) -> CallError {
        match error {
            zbus::Error::MethodError(name, text, _) => CallError::Remote {
                text: text.unwrap_or_else(|| name.to_string()),
                name: name.to_string(),
            },
            other => CallError::Bus(other),
        }
    }
}

pub(crate) struct Target<'a> {
    pub service: &'a str,
    pub path: &'a str,
    pub interface: &'a str,
}

pub(crate) async fn call<B>(
    connection: &Connection,
    target: &Target<'_>,
    method: &str,
    body: &B,
    within: Duration,
) -> Result<(), CallError>
where
    B: serde::Serialize + DynamicType,
{
    let proxy = objmgr::plain(connection, target.service, target.path, target.interface).await?;
    let answer = proxy.call_with_flags::<_, B, ()>(method, MethodFlags::NoAutoStart.into(), body);
    time::timeout(within, answer)
        .await
        .map_err(|_| CallError::TimedOut(within))??;
    Ok(())
}

pub(crate) async fn set_flag(
    connection: &Connection,
    target: &Target<'_>,
    name: &str,
    on: bool,
    within: Duration,
) -> Result<(), CallError> {
    let properties = Target {
        service: target.service,
        path: target.path,
        interface: PROPERTIES,
    };
    let body = (target.interface, name, Value::from(on));
    call(connection, &properties, "Set", &body, within).await
}
