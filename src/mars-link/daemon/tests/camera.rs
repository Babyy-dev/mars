#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]

use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use mars_link_camera::feed::FeedReader;
use mars_link_camera::feed::FromMonitor;
use mars_link_camera::feed::ToMonitor;
use mars_link_camera::record::CameraFrame;
use mars_link_proto::PairingCode;
use mars_link_proto::RecordReader;
use mars_link_proto::Session;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::net::UnixListener;
use tokio::net::UnixStream;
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

type CameraRow = (String, String, String, Vec<String>);

fn feed_dir() -> PathBuf {
    std::env::temp_dir().join(format!("mars-link-camera-test-{}", std::process::id()))
}

fn start(name: &str, feed: Option<&PathBuf>) -> (Running, String) {
    common::spawn(
        &format!("mars-link-camera-{name}-{}", std::process::id()),
        |daemon, state| {
            daemon.arg("--state").arg(state);
            if let Some(feed) = feed {
                daemon.env("MARS_LINK_CAMERA_FEED", feed);
            }
        },
    )
}

struct Monitor {
    stream: UnixStream,
    reader: FeedReader,
}

impl Monitor {
    async fn heard(&mut self) -> ToMonitor {
        let mut buffer = [0; 4096];
        loop {
            if let Some((kind, payload)) = self.reader.next_message().unwrap() {
                return ToMonitor::read(kind, &payload).unwrap();
            }
            let read = time::timeout(WAIT, self.stream.read(&mut buffer))
                .await
                .unwrap()
                .unwrap();
            assert!(read > 0, "the daemon closed the feed");
            self.reader.push(&buffer[..read]);
        }
    }

    async fn tell(&mut self, message: FromMonitor) {
        self.stream.write_all(&message.message()).await.unwrap();
    }
}

struct Device {
    key: String,
    stream: TcpStream,
    records: RecordReader,
    session: Session,
}

impl Device {
    async fn packet(&mut self, kind: &str) -> Value {
        loop {
            let record = read_record(&mut self.stream, &mut self.records).await;
            let message = self.session.opener.open(&record).unwrap().unwrap();
            let packet: Value = serde_json::from_slice(&message).unwrap();
            if packet["type"] == kind {
                return packet["body"].clone();
            }
        }
    }

    async fn send(&mut self, kind: &str, body: Value) {
        send_packet(&mut self.stream, &mut self.session.sealer, kind, body).await;
    }

    async fn send_record(&mut self, message: &[u8]) {
        let sealed = self.session.sealer.seal(message);
        self.stream.write_all(&sealed).await.unwrap();
    }
}

async fn linked_device(proxy: &Proxy<'_>) -> Device {
    let code: String = proxy.call("StartPairing", &()).await.unwrap();
    let laptop = code.parse::<PairingCode>().unwrap().laptop;
    let _: () = proxy.call("CancelPairing", &()).await.unwrap();
    let device = identity_dialled_by(&laptop);
    let key = device.public().to_string();
    let (code, paired) = pair(proxy, &device).await;
    let (stream, records, session) = announce_and_be_dialled(&device, &code, &paired).await;
    wait_until_linked(proxy).await;
    Device {
        key,
        stream,
        records,
        session,
    }
}

async fn cameras_once(proxy: &Proxy<'_>, wanted: impl Fn(&[CameraRow]) -> bool) -> Vec<CameraRow> {
    for _ in 0..100 {
        let rows: Vec<CameraRow> = proxy.call("Cameras", &()).await.unwrap();
        if wanted(&rows) {
            return rows;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    panic!("Cameras never showed what was told");
}

fn lenses() -> Vec<String> {
    vec!["back".to_owned(), "front".to_owned()]
}

async fn open_feed(path: &Path, listener: &UnixListener) -> Monitor {
    assert!(path.exists());
    let (stream, _) = time::timeout(WAIT, listener.accept())
        .await
        .unwrap()
        .unwrap();
    Monitor {
        stream,
        reader: FeedReader::default(),
    }
}

async fn check_capabilities(device: &mut Device) {
    device.send("mars.capabilities", json!({})).await;
    let answer = device.packet("mars.capabilities").await;
    let heard = |side: &str, kind: &str| answer[side].as_array().unwrap().contains(&json!(kind));
    assert!(heard("incomingCapabilities", "mars.camera.state"));
    for kind in ["start", "stop", "keyframe", "ack"] {
        assert!(heard(
            "outgoingCapabilities",
            &format!("mars.camera.{kind}")
        ));
    }
}

async fn tell_state(device: &mut Device, state: &str) {
    let body = json!({"state": state, "lenses": ["back", "front"]});
    device.send("mars.camera.state", body).await;
}

async fn choose_the_front_lens(proxy: &Proxy<'_>, monitor: &mut Monitor, key: &str) {
    let _: () = proxy
        .call("SetCameraSource", &(key, "front"))
        .await
        .unwrap();
    let key = key.to_owned();
    assert_eq!(monitor.heard().await, ToMonitor::Use { key: key.clone() });
    let source: (String, String) = proxy.call("CameraSource", &()).await.unwrap();
    assert_eq!(source, (key.clone(), "front".to_owned()));
    let refused = proxy
        .call::<_, _, ()>("SetCameraSource", &(key, "side"))
        .await;
    assert!(refused.is_err());
}

async fn stream_fifteen_frames(device: &mut Device, monitor: &mut Monitor) {
    let mut sent = Vec::new();
    for number in 1..=15_u32 {
        let access_unit: Vec<u8> = [0, 0, 0, 1]
            .into_iter()
            .chain((0..number * 97).map(|at| u8::try_from(at % 251).unwrap()))
            .collect();
        let frame = CameraFrame {
            keyframe: number == 1,
            rotation: 90,
            frame: number + 100,
            captured_us: 1_000_000 + u64::from(number) * 33_333,
        };
        device.send_record(&frame.message(&access_unit)).await;
        sent.push(ToMonitor::Frame {
            keyframe: frame.keyframe,
            rotation: 90,
            captured_us: frame.captured_us,
            access_unit,
        });
    }
    for expected in sent {
        assert_eq!(monitor.heard().await, expected);
    }
    assert_eq!(
        device.packet("mars.camera.ack").await,
        json!({"frame": 115})
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_phone_camera_reaches_the_monitor_only_while_it_is_wanted() {
    let dir = feed_dir();
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("feed");
    let listener = UnixListener::bind(&path).unwrap();
    let (_running, address) = start("feed", Some(&path));
    let mut monitor = open_feed(&path, &listener).await;
    let proxy = link_proxy(&address).await;
    let mut device = linked_device(&proxy).await;
    let key = device.key.clone();
    check_capabilities(&mut device).await;

    tell_state(&mut device, "idle").await;
    let offer = ToMonitor::Offer {
        key: key.clone(),
        name: "Test tablet".to_owned(),
        lenses: lenses(),
    };
    assert_eq!(monitor.heard().await, offer);
    let ready = (key.clone(), "ready".to_owned(), String::new(), lenses());
    cameras_once(&proxy, |rows| rows == [ready.clone()]).await;
    choose_the_front_lens(&proxy, &mut monitor, &key).await;

    let (on, key) = (true, key.clone());
    monitor.tell(FromMonitor::Want { on, key }).await;
    let start = device.packet("mars.camera.start").await;
    assert_eq!(
        start,
        json!({"lens": "front", "width": 1920, "height": 1080, "fps": 30})
    );
    cameras_once(&proxy, |rows| rows[0].1 == "starting").await;
    tell_state(&mut device, "streaming").await;
    stream_fifteen_frames(&mut device, &mut monitor).await;

    let (source, showing) = (device.key.clone(), device.key.clone());
    monitor.tell(FromMonitor::State { source, showing }).await;
    cameras_once(&proxy, |rows| rows[0].1 == "on").await;
    let key = device.key.clone();
    monitor.tell(FromMonitor::Keyframe { key }).await;
    assert_eq!(device.packet("mars.camera.keyframe").await, json!({}));
    let (on, key) = (false, device.key.clone());
    monitor.tell(FromMonitor::Want { on, key }).await;
    assert_eq!(device.packet("mars.camera.stop").await, json!({}));
    cameras_once(&proxy, |rows| rows == [ready.clone()]).await;

    let key = device.key.clone();
    drop(device);
    assert_eq!(monitor.heard().await, ToMonitor::Gone { key });
    cameras_once(&proxy, <[CameraRow]>::is_empty).await;
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "current_thread")]
async fn without_a_feed_the_camera_is_off_in_test_runs() {
    let (_running, address) = start("off", None);
    let proxy = link_proxy(&address).await;
    let refused = proxy
        .call::<_, _, ()>("SetCameraSource", &("", ""))
        .await
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("the camera is off in this mode"),
        "{refused}"
    );
    let source: (String, String) = proxy.call("CameraSource", &()).await.unwrap();
    assert_eq!(source, (String::new(), String::new()));
}
