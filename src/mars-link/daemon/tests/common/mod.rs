use std::io::BufRead;
use std::io::BufReader;
use std::net::Ipv4Addr;
use std::net::SocketAddr;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;
use std::time::SystemTime;

use futures_util::StreamExt;
use mars_link_proto::Beacon;
use mars_link_proto::BeaconKey;
use mars_link_proto::BeaconKind;
use mars_link_proto::Identity;
use mars_link_proto::Joining;
use mars_link_proto::KnownPeer;
use mars_link_proto::Paired;
use mars_link_proto::PairingCode;
use mars_link_proto::RecordReader;
use mars_link_proto::Sealer;
use mars_link_proto::Session;
use mars_link_proto::answer;
use mars_link_proto::beacon_port;
use mars_link_proto::frame_record;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio::net::UdpSocket;
use tokio::time;
use zbus::Connection;
use zbus::Proxy;

pub(crate) const WAIT: Duration = Duration::from_secs(10);

pub(crate) struct Running {
    bus: Child,
    daemon: Child,
    pub(crate) state: PathBuf,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.daemon.kill().ok();
        self.bus.kill().ok();
        self.daemon.wait().ok();
        self.bus.wait().ok();
        std::fs::remove_dir_all(&self.state).ok();
    }
}

pub(crate) fn spawn(
    directory: &str,
    configure: impl FnOnce(&mut Command, &Path),
) -> (Running, String) {
    let mut bus = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut address = String::new();
    BufReader::new(bus.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    let address = address.trim().to_owned();
    let state = Path::new(env!("CARGO_TARGET_TMPDIR")).join(directory);
    let mut command = Command::new(env!("CARGO_BIN_EXE_mars-link"));
    command.env("DBUS_SESSION_BUS_ADDRESS", &address);
    configure(&mut command, &state);
    let daemon = command.spawn().unwrap();
    (Running { bus, daemon, state }, address)
}

pub(crate) async fn link_proxy(address: &str) -> Proxy<'static> {
    let connection = zbus::connection::Builder::address(address)
        .unwrap()
        .build()
        .await
        .unwrap();
    for _ in 0..100 {
        let proxy = proxy_on(&connection).await;
        if proxy.call_method("Devices", &()).await.is_ok() {
            return proxy;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    panic!("mars-link never answered on the bus");
}

pub(crate) async fn proxy_on(connection: &Connection) -> Proxy<'static> {
    Proxy::new(
        connection,
        "org.mars.Link",
        "/org/mars/Link",
        "org.mars.Link1",
    )
    .await
    .unwrap()
}

pub(crate) async fn pair(proxy: &Proxy<'_>, device: &Identity) -> (PairingCode, Paired) {
    let code: String = proxy.call("StartPairing", &()).await.unwrap();
    let code: PairingCode = code.parse().unwrap();
    let mut requests = proxy.receive_signal("PairingRequest").await.unwrap();
    let (joining, hello) = Joining::start(device, &code, "Test tablet");
    let mut stream = TcpStream::connect(code.addresses[0]).await.unwrap();
    stream.write_all(&frame_record(&hello)).await.unwrap();
    time::timeout(WAIT, requests.next()).await.unwrap().unwrap();
    let accepted: bool = proxy.call("AnswerPairing", &(true,)).await.unwrap();
    assert!(accepted);
    let reply = read_record(&mut stream, &mut RecordReader::default()).await;
    (code, joining.finish(&reply).unwrap())
}

pub(crate) async fn read_record(stream: &mut TcpStream, records: &mut RecordReader) -> Vec<u8> {
    let mut buffer = [0; 4096];
    loop {
        if let Some(record) = records.next_record() {
            return record;
        }
        let read = time::timeout(WAIT, stream.read(&mut buffer))
            .await
            .unwrap()
            .unwrap();
        assert!(read > 0, "the laptop closed the stream");
        records.push(&buffer[..read]);
    }
}

pub(crate) fn identity_dialled_by(laptop: &mars_link_proto::PublicKey) -> Identity {
    loop {
        let device = Identity::generate();
        if device.public() > *laptop {
            return device;
        }
    }
}

const CORE_MESSAGE: u8 = 1;

pub(crate) async fn announce_and_be_dialled(
    device: &Identity,
    code: &PairingCode,
    paired: &Paired,
) -> (TcpStream, RecordReader, Session) {
    let link_listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).await.unwrap();
    let beacon = Beacon {
        sent_at: SystemTime::now(),
        link_port: link_listener.local_addr().unwrap().port(),
        kind: BeaconKind::Announce,
    };
    let datagram = BeaconKey::for_sender(&paired.secret, &device.public()).seal(beacon);
    let port = beacon_port(&paired.secret, SystemTime::now());
    let sender = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await.unwrap();
    sender
        .send_to(&datagram, SocketAddr::new(code.addresses[0].ip(), port))
        .await
        .unwrap();

    let (mut stream, _) = time::timeout(WAIT, link_listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut records = RecordReader::default();
    let initiation = read_record(&mut stream, &mut records).await;
    let known = [KnownPeer {
        key: paired.peer,
        secret: &paired.secret,
        last_accepted: None,
    }];
    let answered = answer(device, &known, &initiation).unwrap();
    stream
        .write_all(&frame_record(&answered.reply))
        .await
        .unwrap();
    let mut session = answered.session;
    let told = read_record(&mut stream, &mut records).await;
    let networks = session.opener.open(&told).unwrap().unwrap();
    assert_eq!(
        networks.first(),
        Some(&CORE_MESSAGE),
        "the laptop's networks come first"
    );
    (stream, records, session)
}

pub(crate) async fn wait_until_linked(proxy: &Proxy<'_>) {
    for _ in 0..100 {
        let devices: Vec<(String, String, String, String, bool)> =
            proxy.call("Devices", &()).await.unwrap();
        if devices[0].2 == "wifi" {
            return;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the device never showed as linked");
}

pub(crate) async fn send_packet(
    stream: &mut TcpStream,
    sealer: &mut Sealer,
    kind: &str,
    body: serde_json::Value,
) {
    let packet = serde_json::json!({"id": 1, "type": kind, "body": body});
    stream
        .write_all(&sealer.seal(&serde_json::to_vec(&packet).unwrap()))
        .await
        .unwrap();
}
