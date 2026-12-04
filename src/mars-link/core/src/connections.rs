use std::io;
use std::net::IpAddr;
use std::net::SocketAddr;
use std::time::Duration;

use mars_link_proto::Dialing;
use mars_link_proto::PublicKey;
use mars_link_proto::RecordReader;
use mars_link_proto::Session;
use socket2::SockRef;
use socket2::TcpKeepalive;
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time;

use crate::carrier::Carrier;
use crate::carrier::Route;
use crate::carrier::Via;
use crate::hub::HubEvent;
use crate::records_io::HANDSHAKE_TIMEOUT;
use crate::records_io::exchange_greetings;
use crate::records_io::read_cable_initiation;
use crate::records_io::read_message_in_time;
use crate::records_io::read_record;
use crate::records_io::read_record_in_time;
use crate::records_io::write_record;

const KEEPALIVE_IDLE: Duration = Duration::from_secs(25);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(5);
const KEEPALIVE_PROBES: u32 = 3;
const UNACKNOWLEDGED_LIMIT: Duration = Duration::from_secs(40);
const UNSENT_LIMIT_BYTES: u32 = 128 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum LinkFailed {
    #[error("no paired device has that key")]
    NotPaired,
    #[error("the other side is not a paired device, or answered wrongly")]
    Refused,
    #[error("already linked another way: no Bluetooth link needed")]
    AlreadyLinked,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub(crate) type LinkReply = oneshot::Sender<Result<PublicKey, LinkFailed>>;

pub(crate) struct Listening(JoinHandle<()>);

impl Drop for Listening {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(crate) fn spawn_listener(listener: TcpListener, events: mpsc::Sender<HubEvent>) -> Listening {
    Listening(tokio::spawn(async move {
        while let Ok((stream, from)) = listener.accept().await {
            let events = events.clone();
            tokio::spawn(async move {
                let Ok(local) = stream.local_addr() else {
                    return;
                };
                let Ok(carrier) = tcp_carrier(stream) else {
                    return;
                };
                let route = Route::Network {
                    peer: from,
                    local: local.ip(),
                };
                let reading = read_network_initiation(carrier, route);
                if let Ok(Ok(event)) = time::timeout(HANDSHAKE_TIMEOUT, reading).await {
                    events.send(event).await.ok();
                }
            });
        }
    }))
}

async fn read_network_initiation(mut carrier: Carrier, route: Route) -> io::Result<HubEvent> {
    let mut records = RecordReader::default();
    let message = read_record(&mut carrier, &mut records).await?;
    Ok(HubEvent::Initiation(Initiation {
        carrier,
        records,
        route,
        message,
        reply: None,
    }))
}

pub(crate) async fn read_bluetooth_opening(mut carrier: Carrier) -> io::Result<HubEvent> {
    let mut records = RecordReader::default();
    let message = read_record_in_time(&mut carrier, &mut records).await?;
    Ok(HubEvent::BluetoothOpened(Initiation {
        carrier,
        records,
        route: Route::Bluetooth,
        message,
        reply: None,
    }))
}

pub(crate) async fn accept_cable_initiation(
    mut carrier: Carrier,
    reply: LinkReply,
) -> io::Result<HubEvent> {
    let mut records = RecordReader::default();
    let message = read_cable_initiation(&mut carrier, &mut records).await?;
    Ok(HubEvent::Initiation(Initiation {
        carrier,
        records,
        route: Route::Cable,
        message,
        reply: Some(reply),
    }))
}

pub(crate) struct Initiation {
    pub(crate) carrier: Carrier,
    pub(crate) records: RecordReader,
    pub(crate) route: Route,
    pub(crate) message: Vec<u8>,
    pub(crate) reply: Option<LinkReply>,
}

pub(crate) enum DialPath {
    Tcp(SocketAddr),
    Carried(Carrier, Route),
}

pub(crate) struct Dial {
    pub(crate) peer: PublicKey,
    pub(crate) path: DialPath,
    pub(crate) dialing: Dialing,
    pub(crate) initiation: Vec<u8>,
    pub(crate) reply: Option<LinkReply>,
}

pub(crate) struct Dialed {
    pub(crate) peer: PublicKey,
    pub(crate) route: Route,
    pub(crate) carrier: Carrier,
    pub(crate) records: RecordReader,
    pub(crate) session: Session,
    pub(crate) reply: Option<LinkReply>,
}

pub(crate) fn spawn_dial(dial: Dial, events: mpsc::Sender<HubEvent>) {
    tokio::spawn(async move {
        let Dial {
            peer,
            path,
            dialing,
            initiation,
            reply,
        } = dial;
        let (via, over) = match &path {
            DialPath::Tcp(address) => (Via::Network, address.to_string()),
            DialPath::Carried(_, route) => (route.via(), route.to_string()),
        };
        let event = match dial_and_finish(path, dialing, &initiation).await {
            Ok(Finished {
                carrier,
                records,
                session,
                route,
            }) => HubEvent::Dialed(Dialed {
                peer,
                route,
                carrier,
                records,
                session,
                reply,
            }),
            Err(error) => {
                log::debug!("dialling {peer} over {over} failed: {error}");
                if let Some(reply) = reply {
                    reply.send(Err(error)).ok();
                }
                HubEvent::DialFailed { peer, via }
            }
        };
        events.send(event).await.ok();
    });
}

struct Finished {
    carrier: Carrier,
    records: RecordReader,
    session: Session,
    route: Route,
}

async fn dial_and_finish(
    path: DialPath,
    dialing: Dialing,
    initiation: &[u8],
) -> Result<Finished, LinkFailed> {
    let mut records = RecordReader::default();
    let (mut carrier, route) = match path {
        DialPath::Tcp(address) => {
            let stream = time::timeout(HANDSHAKE_TIMEOUT, TcpStream::connect(address))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
            let local: IpAddr = stream.local_addr()?.ip();
            let route = Route::Network {
                peer: address,
                local,
            };
            (tcp_carrier(stream)?, route)
        }
        DialPath::Carried(mut carrier, route) => {
            if route.greets() {
                exchange_greetings(&mut carrier, &mut records).await?;
            }
            (carrier, route)
        }
    };
    write_record(&mut carrier, initiation).await?;
    let reply = read_message_in_time(&mut carrier, &mut records).await?;
    let session = dialing.finish(&reply).map_err(|_| LinkFailed::Refused)?;
    Ok(Finished {
        carrier,
        records,
        session,
        route,
    })
}

fn tcp_carrier(stream: TcpStream) -> io::Result<Carrier> {
    let keepalive = TcpKeepalive::new()
        .with_time(KEEPALIVE_IDLE)
        .with_interval(KEEPALIVE_INTERVAL)
        .with_retries(KEEPALIVE_PROBES);
    let socket = SockRef::from(&stream);
    socket.set_tcp_keepalive(&keepalive)?;
    socket.set_tcp_user_timeout(Some(UNACKNOWLEDGED_LIMIT))?;
    socket.set_tcp_notsent_lowat(UNSENT_LIMIT_BYTES)?;
    Ok(Box::new(stream))
}
