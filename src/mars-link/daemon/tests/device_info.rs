#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]

use std::collections::HashMap;
use std::time::Duration;

use futures_util::StreamExt;
use mars_link_proto::PairingCode;
use mars_link_proto::RecordReader;
use mars_link_proto::Session;
use tokio::net::TcpStream;
use tokio::time;
use zbus::Proxy;
use zbus::zvariant::OwnedValue;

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

fn start(test: &str) -> (Running, String) {
    common::spawn(
        &format!("mars-link-device-info-test-{}-{test}", std::process::id()),
        |daemon, state| {
            daemon.arg("--state").arg(state);
        },
    )
}

type InfoRow = (String, HashMap<String, OwnedValue>);

struct Linked {
    key: String,
    stream: TcpStream,
    records: RecordReader,
    session: Session,
}

async fn linked_device(proxy: &Proxy<'_>) -> Linked {
    let code: String = proxy.call("StartPairing", &()).await.unwrap();
    let laptop = code.parse::<PairingCode>().unwrap().laptop;
    let _: () = proxy.call("CancelPairing", &()).await.unwrap();
    let device = identity_dialled_by(&laptop);
    let key = device.public().to_string();
    let (code, paired) = pair(proxy, &device).await;
    let (stream, records, session) = announce_and_be_dialled(&device, &code, &paired).await;
    wait_until_linked(proxy).await;
    Linked {
        key,
        stream,
        records,
        session,
    }
}

async fn next_packet(linked: &mut Linked) -> serde_json::Value {
    let record = read_record(&mut linked.stream, &mut linked.records).await;
    serde_json::from_slice(&linked.session.opener.open(&record).unwrap().unwrap()).unwrap()
}

async fn tell(linked: &mut Linked, kind: &str, body: serde_json::Value) {
    send_packet(&mut linked.stream, &mut linked.session.sealer, kind, body).await;
}

async fn rows(proxy: &Proxy<'_>) -> Vec<InfoRow> {
    proxy.call("DeviceInfo", &()).await.unwrap()
}

async fn info_once(
    proxy: &Proxy<'_>,
    shows: impl Fn(&HashMap<String, OwnedValue>) -> bool,
) -> HashMap<String, OwnedValue> {
    for _ in 0..100 {
        if let Some((_, info)) = rows(proxy).await.into_iter().next()
            && shows(&info)
        {
            return info;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the device info never showed what was told");
}

fn value<T: TryFrom<OwnedValue>>(info: &HashMap<String, OwnedValue>, key: &str) -> T {
    let Ok(value) = T::try_from(info[key].try_clone().unwrap()) else {
        panic!("{key} has the wrong type");
    };
    value
}

async fn tell_capabilities(linked: &mut Linked) {
    let incoming = serde_json::json!({"incomingCapabilities": ["mars.device.info.ask"]});
    tell(linked, "mars.capabilities", incoming).await;
    let answer = next_packet(linked).await;
    let heard = |side: &str, kind: &str| {
        answer["body"][side]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!(kind))
    };
    assert!(heard("incomingCapabilities", "mars.device.info"));
    assert!(heard("outgoingCapabilities", "mars.device.info.ask"));
}

async fn every_key_is_listed(proxy: &Proxy<'_>, device: &str) {
    let listed = rows(proxy).await;
    assert_eq!(listed.len(), 1);
    let (key, info) = &listed[0];
    assert_eq!(key, device);
    assert_eq!(info.len(), 13);
    assert_eq!(value::<u32>(info, "battery"), 100);
    assert!((value::<f64>(info, "temperature") - 36.5).abs() < 1e-9);
    assert!(value::<u64>(info, "lastLinked") > 0);
    assert_eq!(
        value::<Vec<String>>(info, "unable"),
        ["sound", "microphone", "webcam", "extend"]
    );
    assert!(value::<bool>(info, "charging"));
    assert_eq!(value::<i32>(info, "fullIn"), 42);
    assert_eq!(value::<u64>(info, "storageFree"), 1000);
    assert_eq!(value::<u64>(info, "storageTotal"), 4000);
    assert_eq!(value::<String>(info, "model"), "SM-X820");
    assert_eq!(value::<String>(info, "android"), "16");
    assert_eq!(value::<String>(info, "title"), "Song");
    assert_eq!(value::<String>(info, "artist"), "Band");
    assert!(value::<bool>(info, "playing"));
}

#[tokio::test(flavor = "current_thread")]
async fn told_info_is_listed_asked_for_and_dropped_with_the_device() {
    let (_running, address) = start("told");
    let proxy = link_proxy(&address).await;
    let mut linked = linked_device(&proxy).await;

    tell_capabilities(&mut linked).await;
    let before = info_once(&proxy, |info| info.contains_key("lastLinked")).await;
    assert_eq!(before.len(), 2, "only the stamp and what the app can't do");

    let mut changed = proxy.receive_signal("DeviceInfoChanged").await.unwrap();
    let body = serde_json::json!({
        "battery": 120,
        "batteryTemp": 365,
        "charging": true,
        "fullIn": 42,
        "storageFree": 1000,
        "storageTotal": 4000,
        "model": "SM-X820",
        "android": "16",
        "playing": {"title": "Song", "artist": "Band", "playing": true},
    });
    tell(&mut linked, "mars.device.info", body).await;
    let signal = time::timeout(WAIT, changed.next()).await.unwrap().unwrap();
    let told: String = signal.body().deserialize().unwrap();
    assert_eq!(told, linked.key);
    info_once(&proxy, |info| info.contains_key("battery")).await;

    every_key_is_listed(&proxy, &linked.key).await;

    tell(
        &mut linked,
        "mars.device.info",
        serde_json::json!({"battery": "full"}),
    )
    .await;
    tell(
        &mut linked,
        "mars.device.info",
        serde_json::json!({"battery": 50, "playing": null}),
    )
    .await;
    let info = info_once(&proxy, |info| !info.contains_key("model")).await;
    assert_eq!(
        info.len(),
        3,
        "the bad body changed nothing, the good one replaced all"
    );
    assert_eq!(value::<u32>(&info, "battery"), 50);

    let _: () = proxy.call("AskDeviceInfo", &()).await.unwrap();
    let mut ask = next_packet(&mut linked).await;
    while ask["type"] != "mars.device.info.ask" {
        ask = next_packet(&mut linked).await;
    }
    assert_eq!(ask["body"], serde_json::json!({}));

    let forgotten: bool = proxy.call("Forget", &(linked.key.clone(),)).await.unwrap();
    assert!(forgotten);
    for _ in 0..100 {
        if rows(&proxy).await.is_empty() {
            return;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the info outlived the device");
}

#[tokio::test(flavor = "current_thread")]
async fn an_unlinked_device_keeps_its_model_android_and_last_link() {
    let (_running, address) = start("unlinked");
    let proxy = link_proxy(&address).await;
    let mut linked = linked_device(&proxy).await;
    tell_capabilities(&mut linked).await;

    let body = serde_json::json!({"battery": 80, "model": "SM-X820", "android": "16"});
    tell(&mut linked, "mars.device.info", body).await;
    let told = info_once(&proxy, |info| info.contains_key("battery")).await;
    assert_eq!(told.len(), 5);
    let linked_at = value::<u64>(&told, "lastLinked");

    drop(linked);
    let info = info_once(&proxy, |info| !info.contains_key("battery")).await;
    assert_eq!(info.len(), 4, "the battery went with the link");
    assert_eq!(value::<String>(&info, "model"), "SM-X820");
    assert_eq!(value::<String>(&info, "android"), "16");
    assert!(value::<u64>(&info, "lastLinked") >= linked_at);
}
