use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use mars_link_proto::Identity;
use mars_link_proto::PairSecret;
use tokio::task::JoinHandle;
use tokio::time;

use crate::hub::DeviceView;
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
const MAIN_PLACE: &str = "main network";

struct Side {
    handle: NodeHandle,
    _notices: Notices,
    running: JoinHandle<()>,
    state: PathBuf,
}

impl Drop for Side {
    fn drop(&mut self) {
        self.running.abort();
        std::fs::remove_dir_all(&self.state).ok();
    }
}

fn seeded(name: &str, me: &Identity, peer: &Identity, secret: [u8; 32]) -> (PathBuf, Store) {
    let state =
        std::env::temp_dir().join(format!("mars-link-one-way-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&state).ok();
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
        _notices: notices,
        running: tokio::spawn(node.run()),
        state,
    }
}

async fn linked(side: &Side) -> bool {
    let devices = side.handle.devices().await.unwrap();
    devices.iter().all(DeviceView::is_linked)
}

#[tokio::test]
async fn the_side_whose_beacon_is_answered_dials_across_a_one_way_router() {
    let main = Identity::generate();
    let guest = Identity::generate();
    let mut secret = [0; 32];
    getrandom::fill(&mut secret).unwrap();

    let (main_state, main_store) = seeded("main", &main, &guest, secret);
    let told_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let known: KnownSubnets = serde_json::from_str(&format!(
        r#"{{"{MAIN_PLACE}": {{"127.0.0.0/30": {told_at}}}}}"#
    ))
    .unwrap();
    main_store.save_known_subnets(&known).unwrap();
    let (guest_state, _) = seeded("guest", &guest, &main, secret);

    let main = start(
        main_state,
        Rig {
            networks: Some(Vec::new()),
            place: Some(MAIN_PLACE.to_owned()),
            deaf: true,
        },
    );
    let guest_network = LocalNetwork {
        address: Ipv4Addr::new(127, 0, 2, 1),
        netmask: Ipv4Addr::new(255, 255, 255, 0),
        broadcast: Ipv4Addr::new(127, 0, 2, 255),
    };
    let guest = start(
        guest_state,
        Rig {
            networks: Some(vec![guest_network]),
            place: Some("guest network".to_owned()),
            deaf: false,
        },
    );

    let both_linked = async {
        while !(linked(&main).await && linked(&guest).await) {
            time::sleep(Duration::from_millis(50)).await;
        }
    };
    time::timeout(WAIT, both_linked)
        .await
        .expect("main reached the guest, heard its answer and dialed it");
}
