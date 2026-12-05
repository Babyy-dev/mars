use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::time::Duration;
use std::time::Instant;

use mars_link_core::NodeHandle;
use mars_link_core::lock;
use mars_link_proto::PublicKey;
use serde::Deserialize;
use serde::Serialize;
use tokio::sync::mpsc;

use crate::layout::Layout;
use crate::layout::Position;
use crate::names::safe_name;
use crate::receiving;
use crate::receiving::ReceiverInput;
use crate::sending;
use crate::sending::Outgoing;
use crate::sending::SenderInput;
use crate::wire;
use crate::wire::Message;

const ENDED_MEMORY: Duration = Duration::from_mins(10);
const TELL_AGAIN: Duration = Duration::from_secs(1);
const MOST_FILES: usize = 100_000;
const MOST_INCOMING_PER_PEER: usize = 8;
const ID_BITS: u32 = 53;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TransferId(pub u64);

impl TransferId {
    fn random() -> Self {
        let mut bytes = [0; 8];
        getrandom::fill(&mut bytes).expect("the system has a random source");
        Self((u64::from_le_bytes(bytes) >> (u64::BITS - ID_BITS)).max(1))
    }
}

impl fmt::Display for TransferId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub mime: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdate {
    pub version_code: u64,
    pub sha256: String,
}

pub trait Sources: Send + 'static {
    fn open(&mut self, index: usize) -> io::Result<File>;
}

pub trait Sinks: Send + 'static {
    fn create(&mut self, index: usize) -> io::Result<File>;
    fn keep(&mut self, index: usize) -> io::Result<String>;
    fn discard(&mut self, index: usize);
}

pub struct ReadyFiles(Vec<Option<File>>);

impl ReadyFiles {
    #[must_use]
    pub fn new(files: Vec<File>) -> Self {
        Self(files.into_iter().map(Some).collect())
    }

    fn take(&mut self, index: usize) -> io::Result<File> {
        self.0
            .get_mut(index)
            .and_then(Option::take)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
}

impl Sources for ReadyFiles {
    fn open(&mut self, index: usize) -> io::Result<File> {
        self.take(index)
    }
}

impl Sinks for ReadyFiles {
    fn create(&mut self, index: usize) -> io::Result<File> {
        self.take(index)
    }

    fn keep(&mut self, _index: usize) -> io::Result<String> {
        Ok(String::new())
    }

    fn discard(&mut self, _index: usize) {}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    NoSpace { free: u64 },
    Declined,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, thiserror::Error)]
pub enum Failure {
    #[error("the device isn't linked")]
    NotLinked,
    #[error("the device didn't answer")]
    NoAnswer,
    #[error("the link was lost")]
    LinkLost,
    #[error("a file couldn't be read")]
    Read,
    #[error("a file couldn't be saved")]
    Write,
    #[error("the other side couldn't save it")]
    PeerFailed,
    #[error("the other side restarted")]
    Forgotten,
    #[error("the other side sent something wrong")]
    Garbled,
    #[error("mars-link is stopping")]
    Stopping,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Done,
    Canceled { here: bool },
    Refused(Refusal),
    Failed(Failure),
}

#[derive(Clone, Debug)]
pub enum TransferEvent {
    Offered {
        transfer: TransferId,
        peer: PublicKey,
        files: Vec<FileInfo>,
        app: Option<AppUpdate>,
    },
    Progress {
        transfer: TransferId,
        done: u64,
        total: u64,
    },
    Saved {
        transfer: TransferId,
        index: usize,
        location: String,
    },
    Ended {
        transfer: TransferId,
        outcome: Outcome,
    },
}

#[derive(Clone)]
pub struct Transfers {
    shared: Arc<Shared>,
}

pub(crate) struct Shared {
    pub(crate) node: NodeHandle,
    events: mpsc::UnboundedSender<TransferEvent>,
    table: Mutex<Table>,
}

#[derive(Default)]
struct Table {
    live: HashMap<TransferId, Entry>,
    ended: HashMap<TransferId, Ended>,
}

enum Entry {
    Sending {
        peer: PublicKey,
        input: mpsc::UnboundedSender<SenderInput>,
        background: bool,
    },
    Offered {
        peer: PublicKey,
        files: Vec<FileInfo>,
    },
    Receiving {
        peer: PublicKey,
        input: mpsc::UnboundedSender<ReceiverInput>,
    },
}

impl Entry {
    fn peer(&self) -> PublicKey {
        match self {
            Self::Sending { peer, .. }
            | Self::Offered { peer, .. }
            | Self::Receiving { peer, .. } => *peer,
        }
    }
}

struct Ended {
    peer: PublicKey,
    at: Instant,
    afterwards: Afterwards,
    told_at: Option<Instant>,
}

#[derive(Clone, Copy)]
pub(crate) enum Afterwards {
    Nothing,
    Ack(Position),
    Cancel(&'static str),
}

impl Transfers {
    #[must_use]
    pub fn new(node: NodeHandle) -> (Self, mpsc::UnboundedReceiver<TransferEvent>) {
        let (events, heard) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared {
            node,
            events,
            table: Mutex::default(),
        });
        (Self { shared }, heard)
    }

    #[must_use]
    pub fn on_message(&self, peer: PublicKey, message: &[u8]) -> bool {
        match wire::read(message) {
            None => false,
            Some(Ok(message)) => {
                self.shared.route(peer, message);
                true
            }
            Some(Err(error)) => {
                log::debug!("{peer}: {error}");
                true
            }
        }
    }

    #[must_use]
    pub fn send(
        &self,
        peer: PublicKey,
        files: Vec<FileInfo>,
        sources: Box<dyn Sources>,
    ) -> TransferId {
        self.start_sending(peer, files, sources, None)
    }

    #[must_use]
    pub fn send_app_update(
        &self,
        peer: PublicKey,
        file: FileInfo,
        source: Box<dyn Sources>,
        app: AppUpdate,
    ) -> TransferId {
        self.start_sending(peer, vec![file], source, Some(app))
    }

    fn start_sending(
        &self,
        peer: PublicKey,
        files: Vec<FileInfo>,
        sources: Box<dyn Sources>,
        app: Option<AppUpdate>,
    ) -> TransferId {
        let transfer = TransferId::random();
        let (input, heard) = mpsc::unbounded_channel();
        let entry = Entry::Sending {
            peer,
            input,
            background: app.is_some(),
        };
        self.shared.table().live.insert(transfer, entry);
        let outgoing = Outgoing {
            transfer,
            peer,
            files,
            sources,
            app,
        };
        tokio::spawn(sending::run(Arc::clone(&self.shared), outgoing, heard));
        transfer
    }

    #[must_use]
    pub fn accept(&self, transfer: TransferId, sinks: Box<dyn Sinks>) -> bool {
        let (input, heard) = mpsc::unbounded_channel();
        let (peer, files) = {
            let mut table = self.shared.table();
            let Some(Entry::Offered { peer, files }) = table.live.remove(&transfer) else {
                return false;
            };
            table
                .live
                .insert(transfer, Entry::Receiving { peer, input });
            (peer, files)
        };
        let Some(layout) = Layout::new(files.iter().map(|file| file.size).collect()) else {
            return false;
        };
        let incoming = receiving::Incoming {
            transfer,
            peer,
            layout,
            sinks,
        };
        tokio::spawn(receiving::run(Arc::clone(&self.shared), incoming, heard));
        true
    }

    #[must_use]
    pub fn refuse(&self, transfer: TransferId, refusal: Refusal) -> bool {
        let peer = {
            let mut table = self.shared.table();
            let Some(Entry::Offered { peer, .. }) = table.live.remove(&transfer) else {
                return false;
            };
            peer
        };
        let answer = match refusal {
            Refusal::NoSpace { free } => {
                wire::answer(transfer, Some((wire::REFUSED_SPACE, Some(free))))
            }
            Refusal::Declined => wire::answer(transfer, Some((wire::REFUSED_DECLINED, None))),
        };
        self.shared.tell(peer, answer);
        self.shared
            .finish(transfer, Outcome::Refused(refusal), Afterwards::Nothing);
        true
    }

    #[must_use]
    pub fn cancel(&self, transfer: TransferId) -> bool {
        let table = self.shared.table();
        match table.live.get(&transfer) {
            Some(Entry::Sending { input, .. }) => input.send(SenderInput::CancelHere).is_ok(),
            Some(Entry::Receiving { input, .. }) => input.send(ReceiverInput::CancelHere).is_ok(),
            Some(Entry::Offered { .. }) => {
                drop(table);
                self.refuse(transfer, Refusal::Declined)
            }
            None => false,
        }
    }
}

impl Shared {
    fn table(&self) -> MutexGuard<'_, Table> {
        lock(&self.table)
    }

    pub(crate) fn foreground_busy(&self) -> bool {
        self.table().live.values().any(|entry| {
            !matches!(
                entry,
                Entry::Sending {
                    background: true,
                    ..
                }
            )
        })
    }

    pub(crate) fn emit(&self, event: TransferEvent) {
        self.events.send(event).ok();
    }

    pub(crate) fn tell(&self, peer: PublicKey, packet: Vec<u8>) {
        let node = self.node.clone();
        tokio::spawn(async move { node.send(peer, packet).await });
    }

    pub(crate) fn finish(&self, transfer: TransferId, outcome: Outcome, afterwards: Afterwards) {
        {
            let mut table = self.table();
            if let Some(entry) = table.live.remove(&transfer) {
                let ended = Ended {
                    peer: entry.peer(),
                    at: Instant::now(),
                    afterwards,
                    told_at: None,
                };
                table.ended.insert(transfer, ended);
            }
            table
                .ended
                .retain(|_, ended| ended.at.elapsed() < ENDED_MEMORY);
        }
        self.emit(TransferEvent::Ended { transfer, outcome });
    }

    fn route(&self, peer: PublicKey, message: Message) {
        let transfer = message.transfer();
        if let Message::Offer(offer) = message {
            self.offered(peer, offer);
            return;
        }
        let mut table = self.table();
        let Some(entry) = table
            .live
            .get(&transfer)
            .filter(|entry| entry.peer() == peer)
        else {
            let reply = matches!(message, Message::Chunk(_))
                .then(|| table.after_the_end(transfer, peer))
                .flatten();
            drop(table);
            if let Some(reply) = reply {
                self.tell(peer, reply);
            }
            return;
        };
        match (entry, message) {
            (Entry::Sending { input, .. }, Message::Answer(answer)) => {
                input.send(SenderInput::Answer(answer)).ok();
            }
            (Entry::Sending { input, .. }, Message::Ack(ack)) => {
                input.send(SenderInput::Ack(ack)).ok();
            }
            (Entry::Sending { input, .. }, Message::Cancel(cancel)) => {
                input.send(SenderInput::CancelThere(cancel.reason)).ok();
            }
            (Entry::Receiving { input, .. }, Message::Chunk(chunk)) => {
                input.send(ReceiverInput::Chunk(chunk)).ok();
            }
            (Entry::Receiving { input, .. }, Message::Cancel(cancel)) => {
                input.send(ReceiverInput::CancelThere(cancel.reason)).ok();
            }
            (Entry::Offered { .. }, Message::Cancel(_)) => {
                drop(table);
                self.finish(
                    transfer,
                    Outcome::Canceled { here: false },
                    Afterwards::Nothing,
                );
            }
            _ => {}
        }
    }

    fn offered(&self, peer: PublicKey, offer: wire::Offer) {
        let transfer = offer.transfer;
        let fits = !offer.files.is_empty()
            && offer.files.len() <= MOST_FILES
            && Layout::new(offer.files.iter().map(|file| file.size).collect()).is_some();
        if !fits {
            self.tell(peer, wire::cancel(transfer, wire::FAILED));
            return;
        }
        let files: Vec<FileInfo> = offer
            .files
            .into_iter()
            .map(|file| FileInfo {
                name: safe_name(&file.name),
                ..file
            })
            .collect();
        {
            let mut table = self.table();
            if table.live.contains_key(&transfer) || table.ended.contains_key(&transfer) {
                return;
            }
            if table.incoming_from(peer) >= MOST_INCOMING_PER_PEER {
                drop(table);
                self.tell(peer, wire::cancel(transfer, wire::FAILED));
                return;
            }
            let entry = Entry::Offered {
                peer,
                files: files.clone(),
            };
            table.live.insert(transfer, entry);
        }
        let total: u64 = files.iter().map(|file| file.size).sum();
        log::info!("{peer} offers {} files, {total} bytes", files.len());
        self.emit(TransferEvent::Offered {
            transfer,
            peer,
            files,
            app: offer.app,
        });
    }
}

impl Table {
    fn incoming_from(&self, peer: PublicKey) -> usize {
        self.live
            .values()
            .filter(|entry| {
                matches!(entry, Entry::Offered { .. } | Entry::Receiving { .. })
                    && entry.peer() == peer
            })
            .count()
    }

    fn after_the_end(&mut self, transfer: TransferId, peer: PublicKey) -> Option<Vec<u8>> {
        let ended = self.ended.entry(transfer).or_insert(Ended {
            peer,
            at: Instant::now(),
            afterwards: Afterwards::Cancel(wire::UNKNOWN),
            told_at: None,
        });
        if ended.peer != peer || ended.told_at.is_some_and(|at| at.elapsed() < TELL_AGAIN) {
            return None;
        }
        ended.told_at = Some(Instant::now());
        match ended.afterwards {
            Afterwards::Nothing => None,
            Afterwards::Ack(end) => Some(wire::ack(transfer, end, false)),
            Afterwards::Cancel(reason) => Some(wire::cancel(transfer, reason)),
        }
    }
}
