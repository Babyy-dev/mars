use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

use mars_link_proto::Opener;
use mars_link_proto::PublicKey;
use mars_link_proto::RecordReader;
use mars_link_proto::Sealer;
use mars_link_proto::Session;
use mars_link_proto::frame_record;
use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWrite;
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::carrier::Carrier;
use crate::carrier::Route;
use crate::hub::HubEvent;
use crate::lane::Lane;
use crate::lane::LaneKind;
use crate::records_io::GREETING;

const OUTGOING_QUEUE: usize = 64;
const BULK_QUEUE: usize = 4;
const LIVE_QUEUE: usize = 16;
const LINK_READ_LEN: usize = 256 * 1024;
const REKEY_AFTER: Duration = Duration::from_hours(1);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LinkId(pub(crate) u64);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Side {
    Dialer,
    Answerer,
}

pub(crate) struct Link {
    pub(crate) id: LinkId,
    pub(crate) side: Side,
    pub(crate) route: Route,
    pub(crate) interface: Option<String>,
    pub(crate) rekey_at: Instant,
    outgoing: mpsc::Sender<Vec<u8>>,
    bulk: mpsc::Sender<Vec<u8>>,
    live: mpsc::Sender<Vec<u8>>,
    task: JoinHandle<()>,
}

pub(crate) struct LinkStart {
    pub(crate) id: LinkId,
    pub(crate) peer: PublicKey,
    pub(crate) side: Side,
    pub(crate) route: Route,
    pub(crate) carrier: Carrier,
    pub(crate) records: RecordReader,
    pub(crate) session: Session,
    pub(crate) first_record: Option<Vec<u8>>,
}

impl Link {
    pub(crate) fn spawn(
        start: LinkStart,
        events: mpsc::Sender<HubEvent>,
        room: Arc<Semaphore>,
    ) -> Self {
        let (outgoing, queued) = mpsc::channel(OUTGOING_QUEUE);
        let (bulk, bulk_queued) = mpsc::channel(BULK_QUEUE);
        let (live, live_queued) = mpsc::channel(LIVE_QUEUE);
        let id = start.id;
        let side = start.side;
        let route = start.route;
        let queues = Queues {
            live: live_queued,
            small: queued,
            bulk: bulk_queued,
        };
        let task = tokio::spawn(run(start, queues, events, room));
        Self {
            id,
            side,
            route,
            interface: route.interface(),
            rekey_at: Instant::now() + REKEY_AFTER,
            outgoing,
            bulk,
            live,
            task,
        }
    }

    pub(crate) fn send_if_open(&self, message: Vec<u8>) -> bool {
        self.outgoing.try_send(message).is_ok()
    }

    pub(crate) fn lane(&self, kind: LaneKind) -> Lane {
        let queue = match kind {
            LaneKind::Bulk => &self.bulk,
            LaneKind::Live => &self.live,
        };
        Lane::new(self.route.via(), queue.clone())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Queues {
    live: mpsc::Receiver<Vec<u8>>,
    small: mpsc::Receiver<Vec<u8>>,
    bulk: mpsc::Receiver<Vec<u8>>,
}

impl Queues {
    async fn next_message(&mut self) -> Option<Vec<u8>> {
        tokio::select! {
            biased;
            Some(message) = self.live.recv() => Some(message),
            message = self.small.recv() => message,
            Some(message) = self.bulk.recv() => Some(message),
        }
    }
}

async fn run(
    start: LinkStart,
    queues: Queues,
    events: mpsc::Sender<HubEvent>,
    room: Arc<Semaphore>,
) {
    let peer = start.peer;
    let id = start.id;
    let via = start.route.via();
    if let Err(error) = carry(start, queues, &events, room).await {
        log::info!("link to {peer} over {via:?} ended: {error}");
    }
    events
        .send(HubEvent::LinkClosed { peer, via, id })
        .await
        .ok();
}

async fn carry(
    start: LinkStart,
    queues: Queues,
    events: &mpsc::Sender<HubEvent>,
    room: Arc<Semaphore>,
) -> anyhow::Result<()> {
    let (reader, writer) = tokio::io::split(start.carrier);
    let Session { sealer, opener } = start.session;
    let incoming = Incoming {
        peer: start.peer,
        events,
        room,
    };
    let reading = read_side(reader, start.records, opener, incoming);
    let writing = write_side(writer, sealer, start.first_record, queues);
    tokio::select! {
        read = reading => read,
        written = writing => written,
    }
}

struct Incoming<'a> {
    peer: PublicKey,
    events: &'a mpsc::Sender<HubEvent>,
    room: Arc<Semaphore>,
}

async fn read_side<R: AsyncRead + Unpin>(
    mut reader: R,
    mut records: RecordReader,
    mut opener: Opener,
    incoming: Incoming<'_>,
) -> anyhow::Result<()> {
    let Incoming { peer, events, room } = incoming;
    let mut buffer = vec![0; LINK_READ_LEN];
    loop {
        while let Some(record) = records.next_record() {
            if record == GREETING {
                anyhow::bail!("the other side opened it afresh");
            }
            let Some(message) = opener.open(&record)? else {
                continue;
            };
            let Ok(room) = Arc::clone(&room).acquire_owned().await else {
                return Ok(());
            };
            let event = HubEvent::Message {
                peer,
                message,
                room,
            };
            if events.send(event).await.is_err() {
                return Ok(());
            }
        }
        let length = reader.read(&mut buffer).await?;
        if length == 0 {
            anyhow::bail!("closed by the other side");
        }
        records.push(&buffer[..length]);
    }
}

async fn write_side<W: AsyncWrite + Unpin>(
    mut writer: W,
    mut sealer: Sealer,
    first_record: Option<Vec<u8>>,
    mut queues: Queues,
) -> anyhow::Result<()> {
    if let Some(record) = first_record {
        writer.write_all(&frame_record(&record)).await?;
        writer.flush().await?;
    }
    while let Some(message) = queues.next_message().await {
        writer.write_all(&sealer.seal(&message)).await?;
        writer.flush().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Senders {
        live: mpsc::Sender<Vec<u8>>,
        small: mpsc::Sender<Vec<u8>>,
        bulk: mpsc::Sender<Vec<u8>>,
    }

    fn queues() -> (Senders, Queues) {
        let (live, live_queued) = mpsc::channel(LIVE_QUEUE);
        let (small, small_queued) = mpsc::channel(OUTGOING_QUEUE);
        let (bulk, bulk_queued) = mpsc::channel(BULK_QUEUE);
        let senders = Senders { live, small, bulk };
        let queues = Queues {
            live: live_queued,
            small: small_queued,
            bulk: bulk_queued,
        };
        (senders, queues)
    }

    #[tokio::test]
    async fn live_messages_go_before_everything_queued_earlier() {
        let (senders, mut queues) = queues();
        senders.bulk.try_send(b"file chunk".to_vec()).unwrap();
        senders.small.try_send(b"packet".to_vec()).unwrap();
        senders.live.try_send(b"audio 1".to_vec()).unwrap();
        senders.live.try_send(b"audio 2".to_vec()).unwrap();
        let mut order = Vec::new();
        for _ in 0..4 {
            order.push(queues.next_message().await.unwrap());
        }
        assert_eq!(
            order,
            [&b"audio 1"[..], b"audio 2", b"packet", b"file chunk"]
        );
    }

    #[tokio::test]
    async fn a_full_live_lane_refuses_instead_of_waiting() {
        let (senders, _queues) = queues();
        let lane = Lane::new(crate::carrier::Via::Network, senders.live);
        for _ in 0..LIVE_QUEUE {
            lane.try_send(vec![0]).unwrap();
        }
        assert_eq!(lane.try_send(vec![0]), Err(crate::lane::LaneBusy::Full));
    }

    #[tokio::test]
    async fn the_writer_ends_with_the_link_after_what_was_queued_live() {
        let (senders, mut queues) = queues();
        drop(senders.small);
        senders.live.try_send(b"audio".to_vec()).unwrap();
        assert_eq!(queues.next_message().await.unwrap(), b"audio");
        assert_eq!(queues.next_message().await, None);
    }
}
