use std::time::Duration;

use futures_util::StreamExt;
use serde_json::{Value, json};
use thiserror::Error;
use tokio::time;
use zbus::Connection;
use zbus::MessageStream;

use super::fprintd::{self, Answer, Device, Listening, Presence, Status};
use super::heard::Told;
use crate::util::bus_call::CallError;
use crate::util::name_owner;
use crate::util::objmgr;

const ANY_FINGER: &str = "any";
const AFTER_NO_MATCH: Duration = Duration::from_millis(250);
const FIRST_RESTART_AFTER: Duration = Duration::from_secs(1);
const LONGEST_RESTART_AFTER: Duration = Duration::from_secs(30);
const IN_USE_RETRY_AFTER: Duration = Duration::from_secs(2);
pub(super) const NO_MATCH: &str = "Fingerprint did not match";
pub(super) const RESTED: &str = "Fingerprint auth disabled (too many failed attempts)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reading {
    Waiting,
    Present(bool),
    Matched,
    Missed,
    NoReader,
    NoPrints,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum UnlockState {
    #[default]
    Off,
    Observing,
    Waiting,
    Rested,
    NoReader,
    NoPrints,
    SwitchedOff,
}

impl UnlockState {
    fn as_str(self) -> &'static str {
        match self {
            UnlockState::Off => "off",
            UnlockState::Observing => "observing",
            UnlockState::Waiting => "waiting",
            UnlockState::Rested => "rested",
            UnlockState::NoReader => "none",
            UnlockState::NoPrints => "no-prints",
            UnlockState::SwitchedOff => "switched-off",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct UnlockShown {
    pub(super) state: UnlockState,
    pub(super) reading: bool,
}

impl UnlockShown {
    #[must_use]
    pub(super) fn to_json(self) -> Value {
        json!({
            "state": self.state.as_str(),
            "reading": self.reading && self.state == UnlockState::Waiting,
        })
    }

    #[must_use]
    pub(super) fn after(self, reading: Reading) -> UnlockShown {
        match reading {
            Reading::Waiting => UnlockShown {
                state: UnlockState::Waiting,
                reading: false,
            },
            Reading::Present(present) => UnlockShown {
                reading: present,
                ..self
            },
            Reading::Missed => self,
            Reading::Matched => UnlockShown::default(),
            Reading::NoReader => UnlockShown::of(UnlockState::NoReader),
            Reading::NoPrints => UnlockShown::of(UnlockState::NoPrints),
        }
    }

    #[must_use]
    pub(super) fn of(state: UnlockState) -> UnlockShown {
        UnlockShown {
            state,
            reading: false,
        }
    }
}

#[derive(Debug, Error)]
enum ReaderError {
    #[error(transparent)]
    Call(#[from] CallError),
    #[error("fprintd stopped sending statuses")]
    Silent,
    #[error("fprintd left the bus")]
    Gone,
}

impl From<zbus::Error> for ReaderError {
    fn from(error: zbus::Error) -> ReaderError {
        ReaderError::Call(error.into())
    }
}

enum Ended {
    Matched,
    NoReader,
    NoPrints,
}

async fn start_verifying(device: &Device) -> Result<Option<Answer>, CallError> {
    match device.answered("VerifyStart", &(ANY_FINGER,)).await {
        Ok(answer) => Ok(Some(answer)),
        Err(error) if error.short_name() == "NoEnrolledPrints" => Ok(None),
        Err(error) => Err(error),
    }
}

async fn verify(connection: &Connection, told: &Told) -> Result<Ended, ReaderError> {
    let device = match fprintd::device(connection).await? {
        Presence::Ready(device) => device,
        Presence::NoDriver | Presence::NotInstalled => return Ok(Ended::NoReader),
    };
    device.claim().await?;
    let ended = match device.listen(fprintd::VERIFY_STATUS).await {
        Ok(mut listening) => follow(&device, &mut listening, told).await,
        Err(error) => Err(error.into()),
    };
    if !matches!(ended, Err(ReaderError::Gone)) {
        device.call_quietly("VerifyStop").await;
        device.call_quietly("Release").await;
    }
    ended
}

async fn follow(
    device: &Device,
    listening: &mut Listening,
    told: &Told,
) -> Result<Ended, ReaderError> {
    let Some(mut started) = start_verifying(device).await? else {
        return Ok(Ended::NoPrints);
    };
    told.reading(Reading::Waiting);
    loop {
        let status = next_status(listening, started, told).await?;
        match status.result.as_str() {
            "verify-match" => return Ok(Ended::Matched),
            "verify-no-match" => told.reading(Reading::Missed),
            _ if !status.done => continue,
            other => {
                log::info!("fingerprint: fprintd ended a scan with {other}: starting it again");
            }
        }
        device.call_quietly("VerifyStop").await;
        time::sleep(AFTER_NO_MATCH).await;
        let Some(again) = start_verifying(device).await? else {
            return Ok(Ended::NoPrints);
        };
        started = again;
        told.reading(Reading::Waiting);
    }
}

async fn next_status(
    listening: &mut Listening,
    started: Answer,
    told: &Told,
) -> Result<Status, ReaderError> {
    loop {
        tokio::select! {
            status = listening.statuses.next() => {
                let Some(Ok(message)) = status else {
                    return Err(ReaderError::Silent);
                };
                if !started.came_before(&message) {
                    continue;
                }
                if let Some(status) = fprintd::status_in(&message) {
                    return Ok(status);
                }
            }
            Some(Ok(change)) = listening.presence.next() => {
                if let Some(present) = fprintd::finger_present_in(&change) {
                    told.reading(Reading::Present(present));
                }
            }
            Some(Ok(change)) = listening.departures.next() => {
                if fprintd::is_departure(&change) {
                    return Err(ReaderError::Gone);
                }
            }
        }
    }
}

pub(super) async fn watch(told: Told) {
    let mut restart_after = FIRST_RESTART_AFTER;
    loop {
        let Some(Bus {
            connection,
            mut owners,
            owner,
        }) = bus().await
        else {
            told.reading(Reading::NoReader);
            return;
        };
        let reading = match verify(&connection, &told).await {
            Ok(Ended::Matched) => Reading::Matched,
            Ok(Ended::NoReader) => Reading::NoReader,
            Ok(Ended::NoPrints) => Reading::NoPrints,
            Err(ReaderError::Call(error)) if fprintd::is_in_use(&error) => {
                log::debug!("fingerprint: the reader is in use; asking again");
                time::sleep(IN_USE_RETRY_AFTER).await;
                continue;
            }
            Err(error) => {
                log::info!(
                    "fingerprint: reader: {error}; trying again in {} s",
                    restart_after.as_secs()
                );
                time::sleep(restart_after).await;
                restart_after = (restart_after * 2).min(LONGEST_RESTART_AFTER);
                continue;
            }
        };
        told.reading(reading);
        if reading == Reading::NoReader && another_fprintd_came(&mut owners, owner).await {
            told.fprintd_came();
        }
        return;
    }
}

struct Bus {
    connection: Connection,
    owners: MessageStream,
    owner: Option<String>,
}

async fn bus() -> Option<Bus> {
    let connection = objmgr::system_bus()
        .await
        .inspect_err(|error| log::warn!("fingerprint: no system bus for fprintd ({error})"))
        .ok()?;
    let owners = fprintd::owner_changes(&connection)
        .await
        .inspect_err(|error| log::warn!("fingerprint: not following fprintd's name ({error})"))
        .ok()?;
    let owner = name_owner::current(&connection, fprintd::FPRINT).await;
    Some(Bus {
        connection,
        owners,
        owner,
    })
}

async fn another_fprintd_came(owners: &mut MessageStream, before: Option<String>) -> bool {
    while let Some(Ok(change)) = owners.next().await {
        let owner = name_owner::changed(&change).and_then(name_owner::Change::owner);
        if owner.is_some() && owner != before {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reading_shows_only_while_waiting() {
        let waiting = UnlockShown::default().after(Reading::Waiting);
        let touched = waiting.after(Reading::Present(true));
        assert_eq!(
            touched.to_json(),
            json!({"state": "waiting", "reading": true})
        );
        let no_reader = touched.after(Reading::NoReader);
        assert_eq!(
            no_reader.to_json(),
            json!({"state": "none", "reading": false})
        );
        let missed = touched.after(Reading::Missed);
        assert_eq!(missed, touched);
        assert_eq!(
            UnlockShown::of(UnlockState::NoPrints)
                .after(Reading::Present(true))
                .to_json(),
            json!({"state": "no-prints", "reading": false})
        );
    }

    #[test]
    fn a_match_ends_the_reading() {
        let waiting = UnlockShown::default()
            .after(Reading::Waiting)
            .after(Reading::Present(true));
        assert_eq!(
            waiting.after(Reading::Matched).to_json(),
            json!({"state": "off", "reading": false})
        );
    }
}
