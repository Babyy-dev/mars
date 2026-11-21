use std::io;
use std::net::SocketAddr;
use std::time::Duration;
use std::time::SystemTime;

use mars_link_proto::Identity;
use mars_link_proto::JoinRequest;
use mars_link_proto::OneTimeSecret;
use mars_link_proto::RecordReader;
use tokio::net::TcpListener;
use tokio::net::tcp::OwnedReadHalf;
use tokio::net::tcp::OwnedWriteHalf;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time;

use crate::hub::HubEvent;
use crate::records_io::read_record_in_time;

pub(crate) const PAIRING_OPEN_FOR: Duration = Duration::from_mins(5);

pub(crate) struct JoinAttempt {
    pub(crate) request: JoinRequest,
    pub(crate) reply_to: OwnedWriteHalf,
    pub(crate) from: SocketAddr,
    pub(crate) _watching: WithdrawalWatch,
}

pub(crate) struct WithdrawalWatch(JoinHandle<()>);

impl Drop for WithdrawalWatch {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(crate) struct Offer {
    pub(crate) secret: OneTimeSecret,
    pub(crate) port: u16,
    pub(crate) code: String,
}

pub(crate) struct PairingWindow {
    pub(crate) waiting: Option<JoinAttempt>,
    pub(crate) offer: Offer,
    pub(crate) closes_at: SystemTime,
    task: JoinHandle<()>,
}

impl PairingWindow {
    pub(crate) fn open(
        listener: TcpListener,
        identity: &Identity,
        offer: Offer,
        events: mpsc::Sender<HubEvent>,
    ) -> Self {
        let identity = Identity::from_private(*identity.private_bytes());
        let secret = offer.secret.clone();
        let task = tokio::spawn(async move {
            let attempt = time::timeout(
                PAIRING_OPEN_FOR,
                first_join(&listener, &identity, &secret, &events),
            )
            .await;
            let event = match attempt {
                Ok(attempt) => HubEvent::JoinRequested(Box::new(attempt)),
                Err(_) => HubEvent::PairingExpired,
            };
            events.send(event).await.ok();
        });
        Self {
            waiting: None,
            offer,
            closes_at: SystemTime::now() + PAIRING_OPEN_FOR,
            task,
        }
    }
}

impl Drop for PairingWindow {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn first_join(
    listener: &TcpListener,
    identity: &Identity,
    secret: &OneTimeSecret,
    events: &mpsc::Sender<HubEvent>,
) -> JoinAttempt {
    loop {
        let Ok((mut stream, from)) = listener.accept().await else {
            continue;
        };
        let mut records = RecordReader::default();
        let Ok(message) = read_record_in_time(&mut stream, &mut records).await else {
            continue;
        };
        if let Ok(request) = JoinRequest::read(identity, secret, &message) {
            let (heard_from, reply_to) = stream.into_split();
            let watching = WithdrawalWatch(tokio::spawn(watch_for_withdrawal(
                heard_from,
                from,
                events.clone(),
            )));
            return JoinAttempt {
                request,
                reply_to,
                from,
                _watching: watching,
            };
        }
    }
}

async fn watch_for_withdrawal(
    heard_from: OwnedReadHalf,
    from: SocketAddr,
    events: mpsc::Sender<HubEvent>,
) {
    let mut byte = [0; 1];
    loop {
        if heard_from.readable().await.is_err() {
            break;
        }
        match heard_from.try_read(&mut byte) {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            _ => break,
        }
    }
    events.send(HubEvent::JoinWithdrawn { from }).await.ok();
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpStream;

    use super::*;

    const QUIET_FOR: Duration = Duration::from_millis(300);

    async fn watched_pair() -> (TcpStream, mpsc::Receiver<HubEvent>, JoinHandle<()>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("bound");
        let address = listener.local_addr().expect("an address");
        let device = TcpStream::connect(address).await.expect("connected");
        let (laptop, from) = listener.accept().await.expect("accepted");
        let (heard_from, _reply_to) = laptop.into_split();
        let (events, heard) = mpsc::channel(1);
        let watch = tokio::spawn(watch_for_withdrawal(heard_from, from, events));
        (device, heard, watch)
    }

    #[tokio::test]
    async fn a_device_still_waiting_is_not_taken_for_gone() {
        let (_device, mut heard, _watch) = watched_pair().await;
        assert!(time::timeout(QUIET_FOR, heard.recv()).await.is_err());
    }

    #[tokio::test]
    async fn a_device_that_closes_has_withdrawn() {
        let (mut device, mut heard, _watch) = watched_pair().await;
        device.shutdown().await.expect("closed");
        let event = time::timeout(QUIET_FOR, heard.recv())
            .await
            .expect("in time");
        assert!(matches!(event, Some(HubEvent::JoinWithdrawn { .. })));
    }
}
