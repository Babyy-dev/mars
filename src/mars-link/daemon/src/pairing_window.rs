use std::net::SocketAddr;
use std::time::Duration;

use mars_link_proto::Identity;
use mars_link_proto::JoinRequest;
use mars_link_proto::OneTimeSecret;
use mars_link_proto::RecordReader;
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time;

use crate::hub::HubEvent;
use crate::records_io::read_record_in_time;

pub(crate) const PAIRING_OPEN_FOR: Duration = Duration::from_mins(5);

pub(crate) struct JoinAttempt {
    pub(crate) request: JoinRequest,
    pub(crate) stream: TcpStream,
    pub(crate) from: SocketAddr,
}

pub(crate) struct PairingWindow {
    pub(crate) waiting: Option<JoinAttempt>,
    task: JoinHandle<()>,
}

impl PairingWindow {
    pub(crate) fn open(
        listener: TcpListener,
        identity: &Identity,
        secret: OneTimeSecret,
        events: mpsc::Sender<HubEvent>,
    ) -> Self {
        let identity = Identity::from_private(*identity.private_bytes());
        let task = tokio::spawn(async move {
            let attempt =
                time::timeout(PAIRING_OPEN_FOR, first_join(&listener, &identity, &secret)).await;
            let event = match attempt {
                Ok(attempt) => HubEvent::JoinRequested(Box::new(attempt)),
                Err(_) => HubEvent::PairingExpired,
            };
            events.send(event).await.ok();
        });
        Self {
            waiting: None,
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
            return JoinAttempt {
                request,
                stream,
                from,
            };
        }
    }
}
