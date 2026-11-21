#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]

use std::time::Duration;

use futures_util::StreamExt;
use mars_link_proto::PairingCode;
use mars_link_proto::RecordReader;
use mars_link_proto::Session;
use tokio::net::TcpStream;
use tokio::time;
use zbus::Proxy;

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
        &format!("mars-link-displays-test-{}", std::process::id()),
        |daemon, state| {
            daemon.arg("--state").arg(state);
        },
    )
}

type DisplayRow = (String, bool, String, String);

async fn displays_once(
    proxy: &Proxy<'_>,
    wanted: impl Fn(&[DisplayRow]) -> bool,
) -> Vec<DisplayRow> {
    for _ in 0..100 {
        let rows: Vec<DisplayRow> = proxy.call("Displays", &()).await.unwrap();
        if wanted(&rows) {
            return rows;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    panic!("Displays never showed what was told");
}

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

async fn tell_display_capabilities(linked: &mut Linked) {
    let able =
        serde_json::json!({"incomingCapabilities": ["mars.display.start", "mars.display.stop"]});
    let Session { sealer, opener } = &mut linked.session;
    send_packet(&mut linked.stream, sealer, "mars.capabilities", able).await;
    let record = read_record(&mut linked.stream, &mut linked.records).await;
    let answer: serde_json::Value =
        serde_json::from_slice(&opener.open(&record).unwrap().unwrap()).unwrap();
    let heard = |side: &str, kind: &str| {
        answer["body"][side]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!(kind))
    };
    for kind in [
        "mars.display.ready",
        "mars.display.ack",
        "mars.display.ended",
        "mars.display.input",
    ] {
        assert!(heard("incomingCapabilities", kind), "{kind}");
    }
    for kind in ["mars.display.start", "mars.display.stop"] {
        assert!(heard("outgoingCapabilities", kind), "{kind}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_device_whose_app_can_be_a_display_is_listed_and_test_runs_never_touch_hyprland() {
    let (_running, address) = start();
    let proxy = link_proxy(&address).await;
    let mut linked = linked_device(&proxy).await;
    tell_display_capabilities(&mut linked).await;
    let none: Vec<DisplayRow> = proxy.call("Displays", &()).await.unwrap();
    assert!(
        none.is_empty(),
        "a device that told no screen can't be a display"
    );

    let mut changed = proxy.receive_signal("DisplaysChanged").await.unwrap();
    let screen = serde_json::json!({"width": 2800, "height": 1752, "rotation": 0, "density": 320});
    let sealer = &mut linked.session.sealer;
    send_packet(&mut linked.stream, sealer, "mars.display", screen).await;
    time::timeout(WAIT, changed.next()).await.unwrap().unwrap();
    let key = linked.key.clone();
    let rows = displays_once(&proxy, |rows| !rows.is_empty()).await;
    assert_eq!(
        rows,
        vec![(key.clone(), true, "off".to_owned(), String::new())]
    );

    for on in [true, false] {
        let refused = proxy
            .call::<_, _, ()>("SetDisplay", &(key.clone(), on))
            .await;
        let reason = refused.unwrap_err().to_string();
        assert!(reason.contains("displays are off in this mode"), "{reason}");
    }
    let refused = proxy
        .call::<_, _, ()>("SetDisplay", &("not a key", true))
        .await;
    assert!(refused.is_err());

    let forgotten: bool = proxy.call("Forget", &(key,)).await.unwrap();
    assert!(forgotten);
    displays_once(&proxy, <[DisplayRow]>::is_empty).await;
}
