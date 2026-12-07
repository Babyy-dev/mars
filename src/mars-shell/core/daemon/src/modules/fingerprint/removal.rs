use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::fprintd::Device;
use super::heard::{Done, Heard};
use super::prints::Slot;
use super::refusals::{self, NOT_REMOVED};
use crate::mailbox::{CmdError, Reply};
use crate::util::send_if_listening;

const LOCKED_FIRST: &str = "Not removed: the screen locked first";

pub(super) enum Removal {
    One(Slot),
    Every,
}

pub(super) struct Removing {
    slots: Vec<Slot>,
    _stop: oneshot::Sender<()>,
}

impl Removing {
    #[must_use]
    pub(super) fn new(slots: Vec<Slot>, stop: oneshot::Sender<()>) -> Removing {
        Removing { slots, _stop: stop }
    }

    #[must_use]
    pub(super) fn slots(&self) -> &[Slot] {
        &self.slots
    }
}

pub(super) struct RemovalJob {
    pub(super) removal: Removal,
    pub(super) slots: Vec<Slot>,
    pub(super) reply: Reply,
    pub(super) stop: oneshot::Receiver<()>,
    pub(super) heard: UnboundedSender<Heard>,
}

pub(super) async fn run(job: RemovalJob) {
    let RemovalJob {
        removal,
        slots,
        reply,
        stop,
        heard,
    } = job;
    let outcome = tokio::select! {
        _ = stop => Err(CmdError::canceled(LOCKED_FIRST.into())),
        deleted = deleted(&removal) => deleted,
    };
    let outcome = match outcome {
        Err(error) if !still_enrolled(&slots).await => {
            log::info!(
                "fingerprint: removed although the removal said: {}",
                error.msg
            );
            Ok(())
        }
        outcome => outcome,
    };
    send_if_listening(
        &heard,
        Heard::Removed {
            slots,
            done: Done { outcome, reply },
        },
    );
}

async fn deleted(removal: &Removal) -> Result<(), CmdError> {
    let device = Device::acquire().await?;
    device
        .claim()
        .await
        .map_err(|error| refusals::claim_refused(&error))?;
    let deleted = match removal {
        Removal::One(slot) => {
            device
                .asking_password("DeleteEnrolledFinger", &(slot.name(),))
                .await
        }
        Removal::Every => device.asking_password("DeleteEnrolledFingers2", &()).await,
    };
    device.call_quietly("Release").await;
    deleted.map_err(|error| {
        if error.is_denied() {
            CmdError::denied(NOT_REMOVED.into())
        } else {
            refusals::failed(&error)
        }
    })
}

async fn still_enrolled(slots: &[Slot]) -> bool {
    match enrolled_now().await {
        Ok(enrolled) => slots
            .iter()
            .any(|slot| enrolled.iter().any(|listed| listed == slot.name())),
        Err(error) => {
            log::info!(
                "fingerprint: can't list the prints after a removal: {}",
                error.msg
            );
            true
        }
    }
}

async fn enrolled_now() -> Result<Vec<String>, CmdError> {
    let device = Device::acquire().await?;
    device
        .enrolled()
        .await
        .map_err(|error| refusals::failed(&error))
}
