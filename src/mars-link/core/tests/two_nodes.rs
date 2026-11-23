#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]

use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use mars_link_core::Carrier;
use mars_link_core::DeviceView;
use mars_link_core::Group;
use mars_link_core::LinkFailed;
use mars_link_core::Node;
use mars_link_core::NodeConfig;
use mars_link_core::NodeHandle;
use mars_link_core::Notice;
use mars_link_core::Notices;
use mars_link_core::Via;
use mars_link_proto::DirectGroup;
use mars_link_proto::Identity;
use mars_link_proto::PairingCode;
use mars_link_proto::PublicKey;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::DuplexStream;
use tokio::io::ReadHalf;
use tokio::io::WriteHalf;
use tokio::sync::mpsc;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::JoinHandle;
use tokio::time;

const WAIT: Duration = Duration::from_secs(10);
const CABLE_BUFFER: usize = 64 * 1024;

struct Side {
    handle: NodeHandle,
    notices: Notices,
    state: PathBuf,
    running: JoinHandle<()>,
}

impl Drop for Side {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.state).ok();
    }
}

fn start(test: &str, name: &str, direct_group: Option<DirectGroup>) -> Side {
    let state = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "mars-link-core-{test}-{name}-{}",
        std::process::id()
    ));
    std::fs::remove_dir_all(&state).ok();
    start_in(state, name, direct_group)
}

fn start_in(state: PathBuf, name: &str, direct_group: Option<DirectGroup>) -> Side {
    let config = NodeConfig {
        state_dir: state.clone(),
        name: name.to_owned(),
        direct_group,
    };
    let (node, handle, notices) = Node::start(config).unwrap();
    let running = tokio::spawn(node.run());
    Side {
        handle,
        notices,
        state,
        running,
    }
}

fn test_group() -> DirectGroup {
    DirectGroup {
        name: "DIRECT-ml-test".to_owned(),
        passphrase: "test passphrase".to_owned(),
    }
}

async fn next_message(side: &mut Side) -> (PublicKey, Vec<u8>) {
    loop {
        let notice = time::timeout(WAIT, side.notices.recv())
            .await
            .unwrap()
            .unwrap();
        if let Notice::Message { peer, message } = notice {
            return (peer, message);
        }
    }
}

async fn accept_the_request(laptop: &mut Side) -> String {
    loop {
        let notice = time::timeout(WAIT, laptop.notices.recv())
            .await
            .unwrap()
            .unwrap();
        if let Notice::PairingRequest { name, .. } = notice {
            assert!(laptop.handle.answer_pairing(true).await.unwrap());
            return name;
        }
    }
}

async fn pair(laptop: &mut Side, device: &Side) -> DeviceView {
    let code: PairingCode = laptop
        .handle
        .start_pairing()
        .await
        .unwrap()
        .unwrap()
        .parse()
        .unwrap();
    let joining = tokio::spawn({
        let device = device.handle.clone();
        async move { device.join(code).await }
    });
    accept_the_request(laptop).await;
    joining.await.unwrap().unwrap().unwrap()
}

async fn wait_until_via(side: &Side, via: Via) {
    for _ in 0..200 {
        let devices = side.handle.devices().await.unwrap();
        if devices.iter().all(|device| device.via() == Some(via)) {
            return;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never linked over {via:?}");
}

async fn exchange(from: &Side, to: &mut Side, message: &[u8]) {
    let to_key = to.handle.public_key();
    assert!(from.handle.send(to_key, message.to_vec()).await.unwrap());
    assert_eq!(
        next_message(to).await,
        (from.handle.public_key(), message.to_vec())
    );
}

fn cable() -> (DuplexStream, DuplexStream, JoinHandle<()>) {
    let (laptop_end, mut laptop_middle) = tokio::io::duplex(CABLE_BUFFER);
    let (device_end, mut device_middle) = tokio::io::duplex(CABLE_BUFFER);
    let wire = tokio::spawn(async move {
        tokio::io::copy_bidirectional(&mut laptop_middle, &mut device_middle)
            .await
            .ok();
    });
    (laptop_end, device_end, wire)
}

struct Accessory {
    laptop_opens: mpsc::UnboundedSender<DuplexStream>,
    device_opens: mpsc::UnboundedSender<DuplexStream>,
}

impl Accessory {
    fn plug_in() -> Self {
        let (laptop_wire, device_wire) = tokio::io::duplex(CABLE_BUFFER);
        let (laptop_opens, laptop_opened) = mpsc::unbounded_channel();
        let (device_opens, device_opened) = mpsc::unbounded_channel();
        tokio::spawn(port(laptop_wire, laptop_opened));
        tokio::spawn(port(device_wire, device_opened));
        Self {
            laptop_opens,
            device_opens,
        }
    }

    fn open_on_laptop(&self) -> Carrier {
        open(&self.laptop_opens)
    }

    fn open_on_device(&self) -> Carrier {
        open(&self.device_opens)
    }
}

fn open(opens: &mpsc::UnboundedSender<DuplexStream>) -> Carrier {
    let (end, inner) = tokio::io::duplex(CABLE_BUFFER);
    opens.send(inner).unwrap();
    Box::new(end)
}

async fn port(mut wire: DuplexStream, mut opens: UnboundedReceiver<DuplexStream>) {
    let mut reader: Option<ReadHalf<DuplexStream>> = None;
    let mut writer: Option<WriteHalf<DuplexStream>> = None;
    let mut from_wire = vec![0; CABLE_BUFFER];
    let mut from_open = vec![0; CABLE_BUFFER];
    loop {
        tokio::select! {
            opened = opens.recv() => {
                let Some(opened) = opened else { return };
                let (read_half, write_half) = tokio::io::split(opened);
                reader = Some(read_half);
                writer = Some(write_half);
            }
            read = wire.read(&mut from_wire), if writer.is_some() => {
                let Ok(length @ 1..) = read else { return };
                if let Some(open) = writer.as_mut()
                    && open.write_all(&from_wire[..length]).await.is_err()
                {
                    writer = None;
                }
            }
            read = read_open(&mut reader, &mut from_open) => {
                if let Ok(length @ 1..) = read {
                    wire.write_all(&from_open[..length]).await.unwrap();
                } else {
                    reader = None;
                    writer = None;
                }
            }
        }
    }
}

async fn read_open(
    reader: &mut Option<ReadHalf<DuplexStream>>,
    buffer: &mut [u8],
) -> std::io::Result<usize> {
    match reader {
        Some(reader) => reader.read(buffer).await,
        None => std::future::pending().await,
    }
}

async fn link_by_cable(laptop: &Side, device: &Side, laptop_end: Carrier, device_end: Carrier) {
    let accepting = tokio::spawn({
        let laptop = laptop.handle.clone();
        async move { laptop.accept_cable(laptop_end).await }
    });
    let opened = time::timeout(
        WAIT,
        device
            .handle
            .open_cable(device_end, laptop.handle.public_key()),
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    assert_eq!(opened, laptop.handle.public_key());
    let accepted = accepting.await.unwrap().unwrap().unwrap();
    assert_eq!(accepted, device.handle.public_key());
    wait_until_via(laptop, Via::Cable).await;
    wait_until_via(device, Via::Cable).await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_device_joins_from_the_code_links_and_both_sides_send() {
    let mut laptop = start("join", "Test laptop", Some(test_group()));
    let mut device = start("join", "Test tablet", None);

    let joined = pair(&mut laptop, &device).await;
    assert_eq!(joined.name, "Test laptop");
    assert_eq!(joined.key, laptop.handle.public_key().to_string());
    assert_eq!(joined.direct_group, Some(Group::from(test_group())));
    assert_eq!(joined.presence, laptop.handle.presence_id().to_string());

    wait_until_via(&laptop, Via::Network).await;
    wait_until_via(&device, Via::Network).await;

    exchange(&laptop, &mut device, b"hello").await;
    exchange(&device, &mut laptop, &vec![7; 200_000]).await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_cable_is_preferred_and_pulling_it_falls_back_to_the_network() {
    let mut laptop = start("cable", "Test laptop", None);
    let mut device = start("cable", "Test tablet", None);
    pair(&mut laptop, &device).await;
    wait_until_via(&laptop, Via::Network).await;
    wait_until_via(&device, Via::Network).await;

    let (laptop_end, device_end, wire) = cable();
    link_by_cable(&laptop, &device, Box::new(laptop_end), Box::new(device_end)).await;
    exchange(&laptop, &mut device, b"over the cable").await;

    wire.abort();
    wait_until_via(&laptop, Via::Network).await;
    wait_until_via(&device, Via::Network).await;
    exchange(&device, &mut laptop, b"back on the network").await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_cable_to_an_unknown_laptop_is_refused() {
    let device = start("unknown", "Test tablet", None);
    let (_, device_end, _wire) = cable();
    let stranger = Identity::generate().public();
    let outcome = device
        .handle
        .open_cable(Box::new(device_end), stranger)
        .await
        .unwrap();
    assert!(matches!(outcome, Err(LinkFailed::NotPaired)));
}

#[tokio::test(flavor = "current_thread")]
async fn either_side_opening_the_cable_again_links_again() {
    let mut laptop = start("reopen", "Test laptop", None);
    let mut device = start("reopen", "Test tablet", None);
    pair(&mut laptop, &device).await;
    wait_until_via(&laptop, Via::Network).await;
    let accessory = Accessory::plug_in();

    link_by_cable(
        &laptop,
        &device,
        accessory.open_on_laptop(),
        accessory.open_on_device(),
    )
    .await;
    exchange(&laptop, &mut device, b"first plug").await;

    let device_again = accessory.open_on_device();
    let reopening = tokio::spawn({
        let device = device.handle.clone();
        let laptop_key = laptop.handle.public_key();
        async move { device.open_cable(device_again, laptop_key).await }
    });
    wait_until_via(&laptop, Via::Network).await;
    let accepting = tokio::spawn({
        let laptop = laptop.handle.clone();
        let laptop_again = accessory.open_on_laptop();
        async move { laptop.accept_cable(laptop_again).await }
    });
    time::timeout(WAIT, reopening)
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .unwrap();
    accepting.await.unwrap().unwrap().unwrap();
    wait_until_via(&laptop, Via::Cable).await;
    wait_until_via(&device, Via::Cable).await;
    exchange(&device, &mut laptop, b"after the app started again").await;

    let laptop_again = accessory.open_on_laptop();
    let accepting = tokio::spawn({
        let laptop = laptop.handle.clone();
        async move { laptop.accept_cable(laptop_again).await }
    });
    wait_until_via(&device, Via::Network).await;
    time::timeout(
        WAIT,
        device
            .handle
            .open_cable(accessory.open_on_device(), laptop.handle.public_key()),
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    accepting.await.unwrap().unwrap().unwrap();
    wait_until_via(&laptop, Via::Cable).await;
    wait_until_via(&device, Via::Cable).await;
    exchange(&laptop, &mut device, b"after the daemon started again").await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_pair_made_without_a_group_learns_it_on_the_next_link() {
    let mut laptop = start("learn", "Test laptop", None);
    let device = start("learn", "Test tablet", None);
    let joined = pair(&mut laptop, &device).await;
    assert_eq!(joined.direct_group, None);
    wait_until_via(&device, Via::Network).await;

    laptop.running.abort();
    let _laptop_again = start_in(laptop.state.clone(), "Test laptop", Some(test_group()));
    let learned = Some(Group::from(test_group()));
    for _ in 0..400 {
        let devices = device.handle.devices().await.unwrap();
        if devices.iter().all(|view| view.direct_group == learned) {
            return;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the device never learned the laptop's group");
}
