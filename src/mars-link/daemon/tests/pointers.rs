#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]

use std::time::Duration;

use futures_util::StreamExt;
use mars_link_proto::Opener;
use mars_link_proto::PairingCode;
use mars_link_proto::RecordReader;
use mars_link_proto::Sealer;
use mars_link_proto::Session;
use serde::Deserialize;
use tokio::net::TcpStream;
use tokio::time;
use zbus::Proxy;
use zbus::proxy::SignalStream;
use zbus::zvariant::Type;

mod common;

use common::Running;
use common::WAIT;
use common::announce_and_be_dialled;
use common::identity_dialled_by;
use common::link_proxy;
use common::pair;
use common::read_record;
use common::send_packet;
use common::wait_until_linked;

fn start() -> (Running, String) {
    common::spawn(
        &format!("mars-link-pointers-test-{}", std::process::id()),
        |daemon, state| {
            daemon.arg("--state").arg(state);
        },
    )
}

type Edges = (i32, i32, i32, i32);
type FoldRow = (String, i32, i32, i32, i32, String);
#[derive(Debug, PartialEq, Deserialize, Type)]
struct PointerRow {
    key: String,
    name: String,
    route: String,
    width: u32,
    height: u32,
    rotation: u32,
    width_mm: f64,
    height_mm: f64,
    corners: Vec<u32>,
    cutouts: Vec<Edges>,
    folds: Vec<FoldRow>,
    bluetooth: String,
    link: String,
}

fn landscape_tablet(key: String, link: String) -> PointerRow {
    PointerRow {
        key,
        name: "Test tablet".into(),
        route: String::new(),
        width: 1400,
        height: 876,
        rotation: 0,
        width_mm: 0.0,
        height_mm: 0.0,
        corners: vec![],
        cutouts: vec![],
        folds: vec![],
        bluetooth: "off".into(),
        link,
    }
}

async fn display_told(
    stream: &mut TcpStream,
    sealer: &mut Sealer,
    changed: &mut SignalStream<'_>,
    body: serde_json::Value,
) {
    send_packet(stream, sealer, "mars.display", body).await;
    time::timeout(WAIT, changed.next()).await.unwrap().unwrap();
}

async fn pointers_once(
    proxy: &Proxy<'_>,
    wanted: impl Fn(&[PointerRow]) -> bool,
) -> Vec<PointerRow> {
    for _ in 0..100 {
        let rows: Vec<PointerRow> = proxy.call("Pointers", &()).await.unwrap();
        if wanted(&rows) {
            return rows;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    panic!("Pointers never showed what was told");
}

async fn incoming_capabilities(
    stream: &mut TcpStream,
    records: &mut RecordReader,
    sealer: &mut Sealer,
    opener: &mut Opener,
) -> Vec<serde_json::Value> {
    send_packet(stream, sealer, "mars.capabilities", serde_json::json!({})).await;
    let record = read_record(stream, records).await;
    let answer: serde_json::Value =
        serde_json::from_slice(&opener.open(&record).unwrap().unwrap()).unwrap();
    answer["body"]["incomingCapabilities"]
        .as_array()
        .unwrap()
        .clone()
}

#[tokio::test(flavor = "current_thread")]
async fn a_linked_device_that_tells_its_display_is_listed_and_follows_its_rotation() {
    let (_running, address) = start();
    let proxy = link_proxy(&address).await;
    let code: String = proxy.call("StartPairing", &()).await.unwrap();
    let laptop = code.parse::<PairingCode>().unwrap().laptop;
    let _: () = proxy.call("CancelPairing", &()).await.unwrap();
    let device = identity_dialled_by(&laptop);
    let key = device.public().to_string();
    let (code, paired) = pair(&proxy, &device).await;
    let (mut stream, mut records, session) = announce_and_be_dialled(&device, &code, &paired).await;
    let Session {
        mut sealer,
        mut opener,
    } = session;
    wait_until_linked(&proxy).await;
    let received = incoming_capabilities(&mut stream, &mut records, &mut sealer, &mut opener).await;
    assert!(received.contains(&serde_json::json!("mars.display")));

    let none: Vec<PointerRow> = proxy.call("Pointers", &()).await.unwrap();
    assert!(none.is_empty());

    let mut changed = proxy.receive_signal("PointersChanged").await.unwrap();
    let landscape =
        serde_json::json!({"width": 2800, "height": 1752, "rotation": 0, "density": 320});
    display_told(&mut stream, &mut sealer, &mut changed, landscape).await;
    let rows = pointers_once(&proxy, |rows| !rows.is_empty()).await;
    let link = rows[0].link.clone();
    assert!(["wifi", "wifi_direct"].contains(&link.as_str()), "{link}");
    assert_eq!(rows, vec![landscape_tablet(key.clone(), link)]);

    let nonsense =
        serde_json::json!({"width": 2800, "height": 1752, "rotation": 33, "density": 320});
    send_packet(&mut stream, &mut sealer, "mars.display", nonsense).await;
    let portrait = serde_json::json!({"width": 1752, "height": 2800, "rotation": 90,
        "density": 320, "xdpi": 266.0, "ydpi": 266.0, "corners": [40, 40, 40, 40],
        "cutouts": [], "folds": []});
    display_told(&mut stream, &mut sealer, &mut changed, portrait).await;
    let rows = pointers_once(&proxy, |rows| {
        rows.first().is_some_and(|row| row.rotation == 90)
    })
    .await;
    assert_eq!(
        (rows[0].width, rows[0].height, rows[0].rotation),
        (876, 1400, 90)
    );
    assert!(
        (rows[0].width_mm - 167.3).abs() < 0.1,
        "{}",
        rows[0].width_mm
    );
    assert_eq!(rows[0].corners, vec![20, 20, 20, 20]);
    assert_eq!(rows[0].bluetooth, "off");

    let places = vec![(key.clone(), 1800, 0, 876, 1400)];
    let _: () = proxy.call("PlacePointers", &(places,)).await.unwrap();
    let forgotten: bool = proxy.call("Forget", &(key,)).await.unwrap();
    assert!(forgotten);
    let rows: Vec<PointerRow> = proxy.call("Pointers", &()).await.unwrap();
    assert!(rows.is_empty());
}
