use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use mars_link_proto::Identity;
use mars_link_proto::PairSecret;
use mars_link_proto::PairingCode;
use tokio::io::duplex;
use tokio::task::JoinHandle;
use tokio::time;

use crate::carrier::LinkKind;
use crate::hub::DeviceView;
use crate::hub::Notice;
use crate::hub::Rig;
use crate::networks::LocalNetwork;
use crate::node::Node;
use crate::node::NodeConfig;
use crate::node::NodeHandle;
use crate::notices::Notices;
use crate::private_file::write_private_atomic;
use crate::store::Pair;
use crate::store::Store;
use crate::subnets::KnownSubnets;

const WAIT: Duration = Duration::from_secs(10);
const BLUETOOTH_BUFFER: usize = 4096;
const MAIN_PLACE: &str = "main network";

struct Side {
    handle: NodeHandle,
    notices: Notices,
    running: JoinHandle<()>,
    state: PathBuf,
}

impl Drop for Side {
    fn drop(&mut self) {
        self.running.abort();
        std::fs::remove_dir_all(&self.state).ok();
    }
}

fn fresh_state(name: &str) -> PathBuf {
    let state =
        std::env::temp_dir().join(format!("mars-link-one-way-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&state).ok();
    state
}

fn remember_the_guest_subnet(store: &Store) {
    let told_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let known: KnownSubnets = serde_json::from_str(&format!(
        r#"{{"{MAIN_PLACE}": {{"127.0.0.0/30": {told_at}}}}}"#
    ))
    .unwrap();
    store.save_known_subnets(&known).unwrap();
}

fn seeded(name: &str, me: &Identity, peer: &Identity, secret: [u8; 32]) -> (PathBuf, Store) {
    let state = fresh_state(name);
    let store = Store::open(state.clone()).unwrap();
    write_private_atomic(&state.join("identity"), me.private_bytes()).unwrap();
    let pair = Pair {
        key: peer.public(),
        name: name.to_owned(),
        secret: PairSecret::from_bytes(secret),
        last_accepted: None,
        last_address: None,
        direct_group: None,
    };
    store.save_pairs(&[pair]).unwrap();
    (state, store)
}

fn start(state: PathBuf, rig: Rig) -> Side {
    let config = NodeConfig {
        state_dir: state.clone(),
        name: "test".to_owned(),
        direct_group: None,
    };
    let (mut node, handle, notices) = Node::start(config).unwrap();
    node.rig(rig);
    Side {
        handle,
        notices,
        running: tokio::spawn(node.run()),
        state,
    }
}

async fn linked(side: &Side) -> bool {
    let devices = side.handle.devices().await.unwrap();
    devices.iter().all(DeviceView::is_linked)
}

fn one_way_pair(test: &str) -> (PathBuf, PathBuf) {
    let main = Identity::generate();
    let guest = Identity::generate();
    let mut secret = [0; 32];
    getrandom::fill(&mut secret).unwrap();

    let (main_state, main_store) = seeded(&format!("{test}-main"), &main, &guest, secret);
    remember_the_guest_subnet(&main_store);
    let (guest_state, _) = seeded(&format!("{test}-guest"), &guest, &main, secret);
    (main_state, guest_state)
}

fn start_main(state: PathBuf) -> Side {
    start(
        state,
        Rig {
            networks: Some(Vec::new()),
            place: Some(MAIN_PLACE.to_owned()),
            deaf: true,
        },
    )
}

fn start_guest(state: PathBuf) -> Side {
    start_guest_on(
        state,
        LocalNetwork {
            address: Ipv4Addr::new(127, 0, 2, 1),
            netmask: Ipv4Addr::new(255, 255, 255, 0),
            broadcast: Ipv4Addr::new(127, 0, 2, 255),
        },
    )
}

fn start_guest_on(state: PathBuf, guest_network: LocalNetwork) -> Side {
    start(
        state,
        Rig {
            networks: Some(vec![guest_network]),
            place: Some("guest network".to_owned()),
            deaf: false,
        },
    )
}

async fn both_linked(main: &Side, guest: &Side) {
    while !(linked(main).await && linked(guest).await) {
        time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn the_side_whose_beacon_is_answered_dials_across_a_one_way_router() {
    let (main_state, guest_state) = one_way_pair("answered");
    let main = start_main(main_state);
    let guest = start_guest(guest_state);

    time::timeout(WAIT, both_linked(&main, &guest))
        .await
        .expect("main reached the guest, heard its answer and dialed it");
}

#[tokio::test]
async fn looking_now_announces_without_waiting_out_the_backoff() {
    let (main_state, guest_state) = one_way_pair("look-now");
    let main = start_main(main_state);
    time::sleep(Duration::from_secs(7)).await;
    let guest = start_guest(guest_state);
    main.handle.look_now().await.unwrap();

    time::timeout(Duration::from_secs(4), both_linked(&main, &guest))
        .await
        .expect("main announced at once instead of at its next round, 14 s after it started");
}

#[tokio::test]
async fn a_device_holding_the_code_is_reached_and_dialed_across_a_one_way_router() {
    let main_state = fresh_state("pairing-main");
    remember_the_guest_subnet(&Store::open(main_state.clone()).unwrap());
    let mut main = start_unreachable_main(main_state, true);
    let guest = start_guest_on(
        fresh_state("pairing-guest"),
        LocalNetwork {
            address: Ipv4Addr::new(127, 0, 0, 2),
            netmask: Ipv4Addr::new(255, 255, 255, 252),
            broadcast: Ipv4Addr::new(127, 0, 0, 3),
        },
    );

    let code: PairingCode = main
        .handle
        .start_pairing()
        .await
        .unwrap()
        .unwrap()
        .parse()
        .unwrap();
    let joining = tokio::spawn({
        let handle = guest.handle.clone();
        async move { handle.join(code).await }
    });
    let asked = time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(Notice::PairingRequest { .. }) = main.notices.recv().await {
                return;
            }
        }
    })
    .await;
    asked.expect("main swept the guest's subnet, heard the answer and dialed in for the request");
    assert!(main.handle.answer_pairing(true).await.unwrap());
    let joined = time::timeout(WAIT, joining)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let laptop = joined.expect("paired");
    assert_eq!(
        laptop.address, "127.0.0.1",
        "paired over the laptop's dial, not the code"
    );
}

async fn a_request(side: &mut Side) {
    loop {
        if let Some(Notice::PairingRequest { .. }) = side.notices.recv().await {
            return;
        }
    }
}

async fn link_kinds(side: &Side) -> Vec<Option<LinkKind>> {
    let devices = side.handle.devices().await.unwrap();
    devices.iter().map(|device| device.link).collect()
}

fn start_unreachable_main(state: PathBuf, deaf: bool) -> Side {
    let unreachable = LocalNetwork {
        address: Ipv4Addr::new(192, 0, 2, 1),
        netmask: Ipv4Addr::new(255, 255, 255, 0),
        broadcast: Ipv4Addr::new(192, 0, 2, 255),
    };
    start(
        state,
        Rig {
            networks: Some(vec![unreachable]),
            place: Some(MAIN_PLACE.to_owned()),
            deaf,
        },
    )
}

async fn pair_over_bluetooth(main: &mut Side, guest: &Side) -> DeviceView {
    let code: PairingCode = main
        .handle
        .start_pairing()
        .await
        .unwrap()
        .unwrap()
        .parse()
        .unwrap();
    let joining = tokio::spawn({
        let handle = guest.handle.clone();
        async move { handle.join(code).await }
    });
    while !guest.handle.join_reaching().await.unwrap() {
        time::sleep(Duration::from_millis(20)).await;
    }
    let (laptop_end, device_end) = duplex(BLUETOOTH_BUFFER);
    let accepting = tokio::spawn({
        let handle = main.handle.clone();
        async move { handle.accept_bluetooth(Box::new(laptop_end)).await }
    });
    assert!(
        guest
            .handle
            .offer_join_carrier(Box::new(device_end))
            .await
            .unwrap()
    );
    accepting.await.unwrap().unwrap().unwrap();
    time::timeout(WAIT, a_request(main))
        .await
        .expect("the pairing request came over Bluetooth");
    assert!(main.handle.answer_pairing(true).await.unwrap());
    time::timeout(WAIT, joining)
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .expect("paired")
}

async fn link_over_bluetooth(main: &Side, guest: &Side) {
    let (laptop_end, device_end) = duplex(BLUETOOTH_BUFFER);
    tokio::spawn({
        let handle = main.handle.clone();
        async move { handle.accept_bluetooth(Box::new(laptop_end)).await }
    });
    let linked_to = guest
        .handle
        .open_bluetooth(Box::new(device_end), main.handle.public_key())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(linked_to, main.handle.public_key());
    time::timeout(WAIT, async {
        while link_kinds(main).await != [Some(LinkKind::Bluetooth)]
            || link_kinds(guest).await != [Some(LinkKind::Bluetooth)]
        {
            time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("both sides linked over Bluetooth");
}

#[tokio::test]
async fn a_device_the_network_cant_reach_pairs_and_links_over_bluetooth() {
    let mut main = start_unreachable_main(fresh_state("bluetooth-main"), false);
    let guest = start_guest(fresh_state("bluetooth-guest"));

    let laptop = pair_over_bluetooth(&mut main, &guest).await;
    assert_eq!(laptop.address, "", "no network address was used");
    assert!(!guest.handle.join_reaching().await.unwrap());

    link_over_bluetooth(&main, &guest).await;
    assert!(
        main.handle
            .live_lane(guest.handle.public_key())
            .await
            .unwrap()
            .is_none(),
        "no live streams over Bluetooth"
    );
}
