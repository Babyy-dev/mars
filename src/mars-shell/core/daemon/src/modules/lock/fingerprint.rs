use std::time::Duration;

use futures_util::StreamExt;
use thiserror::Error;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time;
use zbus::Connection;
use zbus::MatchRule;
use zbus::MessageStream;
use zbus::match_rule::Builder as MatchRuleBuilder;
use zbus::message::Type as MessageType;
use zbus::zvariant::OwnedObjectPath;

use crate::util::bus_call::CallError;
use crate::util::objmgr;
use crate::util::send_if_listening;

const FPRINT: &str = "net.reactivated.Fprint";
const MANAGER_PATH: &str = "/net/reactivated/Fprint/Manager";
const MANAGER: &str = "net.reactivated.Fprint.Manager";
const DEVICE: &str = "net.reactivated.Fprint.Device";
const ANY_FINGER: &str = "any";
const CALLER: &str = "";
const CALL_LIMIT: Duration = Duration::from_secs(10);
const AFTER_NO_MATCH: Duration = Duration::from_millis(250);
const FIRST_RESTART_AFTER: Duration = Duration::from_secs(1);
const LONGEST_RESTART_AFTER: Duration = Duration::from_secs(30);
const QUEUED_SIGNALS: usize = 16;
pub(super) const MOST_MISSES: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reading {
    Waiting,
    Matched,
    Missed,
    Rested,
    NoReader,
    NoPrints,
}

#[derive(Debug, Error)]
enum ReaderError {
    #[error(transparent)]
    Call(#[from] CallError),
    #[error("fprintd stopped sending statuses")]
    Silent,
}

enum Ended {
    Matched,
    Rested,
    NoReader,
    NoPrints,
}

impl From<zbus::Error> for ReaderError {
    fn from(error: zbus::Error) -> ReaderError {
        ReaderError::Call(error.into())
    }
}

struct Device {
    proxy: zbus::Proxy<'static>,
}

impl Device {
    async fn call(
        &self,
        method: &str,
        body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
    ) -> Result<(), CallError> {
        let answer = self.proxy.call::<_, _, ()>(method, body);
        time::timeout(CALL_LIMIT, answer)
            .await
            .map_err(|_| CallError::TimedOut(CALL_LIMIT))?
            .map_err(CallError::from)
    }

    async fn stop_and_release(&self) {
        if let Err(error) = self.call("VerifyStop", &()).await {
            log::debug!("lock: fprintd VerifyStop: {error}");
        }
        if let Err(error) = self.call("Release", &()).await {
            log::debug!("lock: fprintd Release: {error}");
        }
    }
}

async fn default_device(connection: &Connection) -> Result<Option<Device>, ReaderError> {
    let manager = objmgr::plain(connection, FPRINT, MANAGER_PATH, MANAGER).await?;
    let asked = manager.call::<_, _, OwnedObjectPath>("GetDefaultDevice", &());
    let path = match time::timeout(CALL_LIMIT, asked).await {
        Err(_) => return Err(CallError::TimedOut(CALL_LIMIT).into()),
        Ok(Err(error)) => {
            let error = CallError::from(error);
            if error.short_name() == "NoSuchDevice" {
                return Ok(None);
            }
            return Err(error.into());
        }
        Ok(Ok(path)) => path,
    };
    let proxy = objmgr::plain(connection, FPRINT, path.as_str(), DEVICE).await?;
    Ok(Some(Device { proxy }))
}

async fn statuses(connection: &Connection, device: &Device) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(FPRINT)?
        .interface(DEVICE)?
        .member("VerifyStatus")?
        .path(device.proxy.path().to_string())
        .map(MatchRuleBuilder::build)?;
    MessageStream::for_match_rule(rule, connection, Some(QUEUED_SIGNALS)).await
}

async fn start_verifying(device: &Device) -> Result<bool, CallError> {
    match device.call("VerifyStart", &(ANY_FINGER,)).await {
        Ok(()) => Ok(true),
        Err(error) if error.short_name() == "NoEnrolledPrints" => Ok(false),
        Err(error) => Err(error),
    }
}

async fn verify(
    connection: &Connection,
    readings: &UnboundedSender<Reading>,
) -> Result<Ended, ReaderError> {
    let Some(device) = default_device(connection).await? else {
        return Ok(Ended::NoReader);
    };
    let mut statuses = statuses(connection, &device).await?;
    device.call("Claim", &(CALLER,)).await?;
    let ended = follow(&device, &mut statuses, readings).await;
    device.stop_and_release().await;
    ended
}

async fn follow(
    device: &Device,
    statuses: &mut MessageStream,
    readings: &UnboundedSender<Reading>,
) -> Result<Ended, ReaderError> {
    let mut misses = 0;
    if !start_verifying(device).await? {
        return Ok(Ended::NoPrints);
    }
    send_if_listening(readings, Reading::Waiting);
    while let Some(Ok(message)) = statuses.next().await {
        let Ok((result, done)) = message.body().deserialize::<(String, bool)>() else {
            continue;
        };
        match result.as_str() {
            "verify-match" => return Ok(Ended::Matched),
            "verify-no-match" => {
                misses += 1;
                send_if_listening(readings, Reading::Missed);
                if misses >= MOST_MISSES {
                    return Ok(Ended::Rested);
                }
            }
            _ if !done => continue,
            other => log::info!("lock: fprintd ended a scan with {other}: starting it again"),
        }
        if let Err(error) = device.call("VerifyStop", &()).await {
            log::debug!("lock: fprintd VerifyStop: {error}");
        }
        time::sleep(AFTER_NO_MATCH).await;
        if !start_verifying(device).await? {
            return Ok(Ended::NoPrints);
        }
        send_if_listening(readings, Reading::Waiting);
    }
    Err(ReaderError::Silent)
}

pub(super) async fn watch(readings: UnboundedSender<Reading>) {
    let mut restart_after = FIRST_RESTART_AFTER;
    loop {
        let connection = match objmgr::system_bus().await {
            Ok(connection) => connection,
            Err(error) => {
                log::warn!("lock: no system bus for fprintd ({error})");
                send_if_listening(&readings, Reading::NoReader);
                return;
            }
        };
        let reading = match verify(&connection, &readings).await {
            Ok(Ended::Matched) => Reading::Matched,
            Ok(Ended::Rested) => Reading::Rested,
            Ok(Ended::NoReader) => Reading::NoReader,
            Ok(Ended::NoPrints) => Reading::NoPrints,
            Err(error) => {
                log::info!(
                    "lock: fingerprint reader: {error}; trying again in {} s",
                    restart_after.as_secs()
                );
                time::sleep(restart_after).await;
                restart_after = (restart_after * 2).min(LONGEST_RESTART_AFTER);
                continue;
            }
        };
        send_if_listening(&readings, reading);
        return;
    }
}
