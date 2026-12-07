use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;
use tokio::task;
use tokio::time;

use super::enrol::{Claimed, EnrolNews};
use super::enrol_statuses::{self, Failure, ScanType, UNKNOWN_ERROR};
use super::fprintd::{self, Device, Listening};
use super::heard::{Heard, Told};
use super::prints::{FULL, Prints};
use super::refusals::{self, LID_SHUT};
use crate::mailbox::{CmdError, Reply};
use crate::module::DEFAULT_COMMAND_TIMEOUT;
use crate::util::bus_call::CallError;
use crate::util::lid;

const ANSWERED_BEFORE_THE_COMMAND_TIMES_OUT: Duration = Duration::from_secs(5);
const START_WITHIN: Duration =
    DEFAULT_COMMAND_TIMEOUT.saturating_sub(ANSWERED_BEFORE_THE_COMMAND_TIMES_OUT);

pub(super) struct EnrolJob {
    pub(super) generation: u64,
    pub(super) root: PathBuf,
    pub(super) reply: Reply,
    pub(super) stop: oneshot::Receiver<()>,
    pub(super) heard: UnboundedSender<Heard>,
}

struct Ready {
    device: Device,
    listening: Listening,
    claimed: Claimed,
}

pub(super) async fn run(job: EnrolJob) {
    let EnrolJob {
        generation,
        root,
        reply,
        mut stop,
        heard,
    } = job;
    let told = Told { generation, heard };
    let readied = tokio::select! {
        _ = &mut stop => return reply.err(refusals::stopped()),
        readied = time::timeout(START_WITHIN, ready(root)) => readied,
    };
    let Ready {
        device,
        mut listening,
        claimed,
    } = match readied {
        Ok(Ok(ready)) => ready,
        Ok(Err(error)) => return told.enrol(EnrolNews::Refused { error, reply }),
        Err(_) => {
            let error = refusals::failed(&CallError::TimedOut(START_WITHIN));
            return told.enrol(EnrolNews::StartFailed { error, reply });
        }
    };
    told.enrol(EnrolNews::Claimed { claimed, reply });
    let finger = (claimed.slot.name(),);
    let started = tokio::select! {
        _ = &mut stop => return stop_and_release(&device).await,
        started = device.asking_password("EnrollStart", &finger) => started,
    };
    match started {
        Ok(()) => told.enrol(EnrolNews::Scanning),
        Err(error) => {
            if error.is_denied() {
                told.enrol(EnrolNews::Dismissed);
            } else {
                log::info!("fingerprint: fprintd didn't start adding: {error}");
                told.enrol(EnrolNews::Failed(Failure::of(UNKNOWN_ERROR)));
            }
            return device.call_quietly("Release").await;
        }
    }
    follow(&device, &mut listening, &mut stop, &told).await;
}

async fn follow(
    device: &Device,
    listening: &mut Listening,
    stop: &mut oneshot::Receiver<()>,
    told: &Told,
) {
    loop {
        tokio::select! {
            _ = &mut *stop => return stop_and_release(device).await,
            status = listening.statuses.next() => {
                let Some(Ok(message)) = status else {
                    told.enrol(EnrolNews::Failed(Failure::interrupted()));
                    return device.call_quietly("Release").await;
                };
                let Some(status) = fprintd::status_in(&message) else {
                    continue;
                };
                let ends = enrol_statuses::ends_enrolment(&status);
                told.enrol(EnrolNews::Status(status));
                if ends {
                    return stop_and_release(device).await;
                }
            }
            Some(Ok(change)) = listening.presence.next() => {
                if let Some(present) = fprintd::finger_present_in(&change) {
                    told.enrol(EnrolNews::Present(present));
                }
            }
            Some(Ok(change)) = listening.departures.next() => {
                if fprintd::is_departure(&change) {
                    told.enrol(EnrolNews::Failed(Failure::interrupted()));
                    return;
                }
            }
        }
    }
}

async fn stop_and_release(device: &Device) {
    device.call_quietly("EnrollStop").await;
    device.call_quietly("Release").await;
}

async fn ready(root: PathBuf) -> Result<Ready, CmdError> {
    let lid_shut = task::spawn_blocking(move || lid::is_shut(&root))
        .await
        .map_err(|error| refusals::failed(&error))?;
    if lid_shut {
        return Err(refusals::unavailable(LID_SHUT));
    }
    let device = Device::acquire().await?;
    let listening = device
        .listen(fprintd::ENROLL_STATUS)
        .await
        .map_err(|error| refusals::failed(&error))?;
    device
        .claim()
        .await
        .map_err(|error| refusals::claim_refused(&error))?;
    match claimed(&device).await {
        Ok(claimed) => Ok(Ready {
            device,
            listening,
            claimed,
        }),
        Err(error) => {
            device.call_quietly("Release").await;
            Err(error)
        }
    }
}

async fn claimed(device: &Device) -> Result<Claimed, CmdError> {
    let enrolled = device
        .enrolled()
        .await
        .map_err(|error| refusals::failed(&error))?;
    let slot = Prints::new(&enrolled, BTreeMap::new())
        .first_free()
        .ok_or_else(|| CmdError::bad_request(FULL.into()))?;
    let scan = device
        .scan_type()
        .await
        .map_or(ScanType::Press, |scan_type| {
            ScanType::from_fprintd(&scan_type)
        });
    let touches = device.enroll_touches().await;
    Ok(Claimed {
        slot,
        scan,
        touches,
    })
}
