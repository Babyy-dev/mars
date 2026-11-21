use tokio::sync::mpsc;

use crate::carrier::Via;

#[derive(Debug, thiserror::Error)]
#[error("the link this lane ran over has ended")]
pub struct LaneClosed;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LaneBusy {
    #[error("the lane is full")]
    Full,
    #[error("the link this lane ran over has ended")]
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LaneKind {
    Bulk,
    Live,
}

#[derive(Clone, Debug)]
pub struct Lane {
    via: Via,
    queue: mpsc::Sender<Vec<u8>>,
}

impl Lane {
    pub(crate) fn new(via: Via, queue: mpsc::Sender<Vec<u8>>) -> Self {
        Self { via, queue }
    }

    #[must_use]
    pub fn via(&self) -> Via {
        self.via
    }

    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.queue.is_closed()
    }

    #[must_use]
    pub fn same_link(&self, other: &Self) -> bool {
        self.queue.same_channel(&other.queue)
    }

    pub fn try_send(&self, message: Vec<u8>) -> Result<(), LaneBusy> {
        self.queue.try_send(message).map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => LaneBusy::Full,
            mpsc::error::TrySendError::Closed(_) => LaneBusy::Closed,
        })
    }

    pub async fn send(&self, message: Vec<u8>) -> Result<(), LaneClosed> {
        self.queue.send(message).await.map_err(|_| LaneClosed)
    }

    pub async fn reserve(&self) -> Result<LaneSlot<'_>, LaneClosed> {
        self.queue
            .reserve()
            .await
            .map(LaneSlot)
            .map_err(|_| LaneClosed)
    }
}

pub struct LaneSlot<'a>(mpsc::Permit<'a, Vec<u8>>);

impl LaneSlot<'_> {
    pub fn send(self, message: Vec<u8>) {
        self.0.send(message);
    }
}
