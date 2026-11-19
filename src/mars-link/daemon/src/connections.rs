use std::io;
use std::net::SocketAddr;

use mars_link_proto::Dialing;
use mars_link_proto::PublicKey;
use mars_link_proto::RecordReader;
use mars_link_proto::Session;
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time;

use crate::hub::HubEvent;
use crate::records_io::HANDSHAKE_TIMEOUT;
use crate::records_io::read_record_in_time;
use crate::records_io::write_record;

pub(crate) fn spawn_listener(
    listener: TcpListener,
    events: mpsc::Sender<HubEvent>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        while let Ok((stream, from)) = listener.accept().await {
            tokio::spawn(read_initiation(stream, from, events.clone()));
        }
    })
}

async fn read_initiation(mut stream: TcpStream, from: SocketAddr, events: mpsc::Sender<HubEvent>) {
    let mut records = RecordReader::default();
    let Ok(initiation) = read_record_in_time(&mut stream, &mut records).await else {
        return;
    };
    let event = HubEvent::Initiation {
        stream,
        records,
        from,
        initiation,
    };
    events.send(event).await.ok();
}

pub(crate) struct Dialed {
    pub(crate) peer: PublicKey,
    pub(crate) address: SocketAddr,
    pub(crate) stream: TcpStream,
    pub(crate) records: RecordReader,
    pub(crate) session: Session,
}

pub(crate) struct Dial {
    pub(crate) peer: PublicKey,
    pub(crate) address: SocketAddr,
    pub(crate) dialing: Dialing,
    pub(crate) initiation: Vec<u8>,
}

pub(crate) fn spawn_dial(dial: Dial, events: mpsc::Sender<HubEvent>) {
    tokio::spawn(async move {
        let peer = dial.peer;
        let address = dial.address;
        let event = match dial_and_finish(dial).await {
            Ok((stream, records, session)) => HubEvent::Dialed(Dialed {
                peer,
                address,
                stream,
                records,
                session,
            }),
            Err(error) => {
                log::debug!("dialling {peer} at {address} failed: {error}");
                HubEvent::DialFailed { peer }
            }
        };
        events.send(event).await.ok();
    });
}

async fn dial_and_finish(dial: Dial) -> io::Result<(TcpStream, RecordReader, Session)> {
    let mut stream = time::timeout(HANDSHAKE_TIMEOUT, TcpStream::connect(dial.address))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
    write_record(&mut stream, &dial.initiation).await?;
    let mut records = RecordReader::default();
    let reply = read_record_in_time(&mut stream, &mut records).await?;
    let session = dial
        .dialing
        .finish(&reply)
        .map_err(|error| io::Error::new(io::ErrorKind::PermissionDenied, error))?;
    Ok((stream, records, session))
}
