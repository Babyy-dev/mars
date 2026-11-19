use std::net::SocketAddr;
use std::time::Duration;
use std::time::Instant;

use mars_link_proto::PublicKey;
use mars_link_proto::RecordReader;
use mars_link_proto::Session;
use mars_link_proto::frame_record;
use socket2::SockRef;
use socket2::TcpKeepalive;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::hub::HubEvent;
use crate::records_io::READ_CHUNK_LEN;

const OUTGOING_QUEUE: usize = 64;
const REKEY_AFTER: Duration = Duration::from_hours(1);
const KEEPALIVE_IDLE: Duration = Duration::from_secs(30);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(10);
const KEEPALIVE_PROBES: u32 = 3;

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
    pub(crate) address: SocketAddr,
    pub(crate) rekey_at: Instant,
    outgoing: mpsc::Sender<Vec<u8>>,
    task: JoinHandle<()>,
}

pub(crate) struct LinkStart {
    pub(crate) id: LinkId,
    pub(crate) peer: PublicKey,
    pub(crate) side: Side,
    pub(crate) address: SocketAddr,
    pub(crate) stream: TcpStream,
    pub(crate) records: RecordReader,
    pub(crate) session: Session,
    pub(crate) first_record: Option<Vec<u8>>,
}

impl Link {
    pub(crate) fn spawn(start: LinkStart, events: mpsc::Sender<HubEvent>) -> Self {
        let (outgoing, queued) = mpsc::channel(OUTGOING_QUEUE);
        let id = start.id;
        let side = start.side;
        let address = start.address;
        let task = tokio::spawn(run(start, queued, events));
        Self {
            id,
            side,
            address,
            rekey_at: Instant::now() + REKEY_AFTER,
            outgoing,
            task,
        }
    }

    pub(crate) fn send_if_open(&self, message: Vec<u8>) -> bool {
        self.outgoing.try_send(message).is_ok()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn run(start: LinkStart, queued: mpsc::Receiver<Vec<u8>>, events: mpsc::Sender<HubEvent>) {
    let peer = start.peer;
    let id = start.id;
    if let Err(error) = carry(start, queued, &events).await {
        log::info!("link to {peer} ended: {error}");
    }
    events.send(HubEvent::LinkClosed { peer, id }).await.ok();
}

async fn carry(
    start: LinkStart,
    mut queued: mpsc::Receiver<Vec<u8>>,
    events: &mpsc::Sender<HubEvent>,
) -> anyhow::Result<()> {
    let keepalive = TcpKeepalive::new()
        .with_time(KEEPALIVE_IDLE)
        .with_interval(KEEPALIVE_INTERVAL)
        .with_retries(KEEPALIVE_PROBES);
    SockRef::from(&start.stream).set_tcp_keepalive(&keepalive)?;
    let (mut reader, mut writer) = start.stream.into_split();
    let Session {
        mut sealer,
        mut opener,
    } = start.session;
    let mut records = start.records;
    if let Some(record) = start.first_record {
        writer.write_all(&frame_record(&record)).await?;
    }
    let mut buffer = vec![0; READ_CHUNK_LEN];
    loop {
        while let Some(record) = records.next_record() {
            if let Some(message) = opener.open(&record)? {
                let event = HubEvent::Message {
                    peer: start.peer,
                    message,
                };
                events.send(event).await?;
            }
        }
        tokio::select! {
            read = reader.read(&mut buffer) => {
                let length = read?;
                if length == 0 {
                    anyhow::bail!("closed by the other side");
                }
                records.push(&buffer[..length]);
            }
            message = queued.recv() => {
                let Some(message) = message else { return Ok(()) };
                writer.write_all(&sealer.seal(&message)).await?;
            }
        }
    }
}
