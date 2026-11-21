#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]

use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;

use mars_link_audio::clock::monotonic_ns;
use mars_link_audio::record::AudioRecord;
use mars_link_proto::PairingCode;
use mars_link_proto::RecordReader;
use mars_link_proto::Session;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::time;
use zbus::Proxy;

const PIPEWIRE_FOR_TESTS: &str = "MARS_LINK_PIPEWIRE";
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

fn start(pipewire: Option<&Path>) -> (Running, String) {
    common::spawn(
        &format!(
            "mars-link-sound-test-{}-{}",
            std::process::id(),
            pipewire.is_some()
        ),
        |daemon, state| {
            daemon
                .arg("--state")
                .arg(state)
                .env_remove(PIPEWIRE_FOR_TESTS);
            if let Some(dir) = pipewire {
                daemon.env(PIPEWIRE_FOR_TESTS, dir);
            }
        },
    )
}

type SoundRow = (String, String, String, String, String, String);
type TogetherRow = (Vec<String>, String);

const DEVICE_AHEAD_NS: u64 = 5_000_000_000;
const NULL_SINK: &str = "rig-null";
const RATE: usize = 48_000;
const TONE_HZ: f32 = 440.0;
const TONE_SECONDS: usize = 3;
const SILENT_MONO_OPUS: [u8; 1] = [0xf8];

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

async fn next_message(linked: &mut Linked) -> Vec<u8> {
    loop {
        let record = read_record(&mut linked.stream, &mut linked.records).await;
        if let Some(message) = linked.session.opener.open(&record).unwrap() {
            return message;
        }
    }
}

async fn next_packet(linked: &mut Linked, kind: &str) -> Value {
    loop {
        let message = next_message(linked).await;
        if let Ok(packet) = serde_json::from_slice::<Value>(&message)
            && packet["type"] == kind
        {
            return packet["body"].clone();
        }
        answer_a_ping(linked, &message).await;
    }
}

async fn answer_a_ping(linked: &mut Linked, message: &[u8]) {
    let device_ns = monotonic_ns() + DEVICE_AHEAD_NS;
    if let Some(pong) = mars_link_audio::record::pong_for(message, device_ns) {
        linked
            .stream
            .write_all(&linked.session.sealer.seal(&pong))
            .await
            .unwrap();
    }
}

async fn send_record(linked: &mut Linked, message: &[u8]) {
    linked
        .stream
        .write_all(&linked.session.sealer.seal(message))
        .await
        .unwrap();
}

async fn tell_sound_capabilities(linked: &mut Linked) {
    let able = json!({
        "incomingCapabilities": ["mars.audio.speaker", "mars.audio.microphone"],
        "outgoingCapabilities": ["mars.audio.state"],
    });
    send_packet(
        &mut linked.stream,
        &mut linked.session.sealer,
        "mars.capabilities",
        able,
    )
    .await;
    let answer = next_packet(linked, "mars.capabilities").await;
    let heard = |side: &str, kind: &str| answer[side].as_array().unwrap().contains(&json!(kind));
    assert!(heard("incomingCapabilities", "mars.audio.state"));
    for kind in ["mars.audio.speaker", "mars.audio.microphone"] {
        assert!(heard("outgoingCapabilities", kind), "{kind}");
    }
}

async fn sound_once(proxy: &Proxy<'_>, wanted: impl Fn(&[SoundRow]) -> bool) -> Vec<SoundRow> {
    for _ in 0..200 {
        let rows: Vec<SoundRow> = proxy.call("Sound", &()).await.unwrap();
        if wanted(&rows) {
            return rows;
        }
        time::sleep(Duration::from_millis(50)).await;
    }
    let rows: Vec<SoundRow> = proxy.call("Sound", &()).await.unwrap();
    panic!("Sound never showed what was wanted: {rows:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn a_device_with_sound_is_listed_and_test_runs_never_touch_pipewire() {
    let (_running, address) = start(None);
    let proxy = link_proxy(&address).await;
    let mut linked = linked_device(&proxy).await;
    tell_sound_capabilities(&mut linked).await;
    let key = linked.key.clone();
    let rows = sound_once(&proxy, |rows| !rows.is_empty()).await;
    let off = "off".to_owned();
    assert_eq!(
        rows,
        vec![(
            key.clone(),
            "Test tablet".to_owned(),
            String::new(),
            off.clone(),
            String::new(),
            off
        )]
    );

    let together: TogetherRow = proxy.call("Together", &()).await.unwrap();
    assert_eq!(together, (Vec::new(), String::new()));
    let refused = proxy
        .call::<_, _, ()>("SetTogether", &(vec!["a", "b"], "A + B"))
        .await;
    let reason = refused.unwrap_err().to_string();
    assert!(reason.contains("sound is off in this mode"), "{reason}");

    let forgotten: bool = proxy.call("Forget", &(key,)).await.unwrap();
    assert!(forgotten);
    sound_once(&proxy, <[SoundRow]>::is_empty).await;
}

struct PrivatePipeWire {
    dir: PathBuf,
    children: Vec<Child>,
}

impl Drop for PrivatePipeWire {
    fn drop(&mut self) {
        for child in self.children.iter_mut().rev() {
            child.kill().ok();
            child.wait().ok();
        }
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

impl PrivatePipeWire {
    fn start() -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("mars-link-pw-{}", std::process::id()));
        let pipewire_d = dir.join("config/pipewire/pipewire.conf.d");
        let wireplumber_d = dir.join("config/wireplumber/wireplumber.conf.d");
        for folder in [
            &pipewire_d,
            &wireplumber_d,
            &dir.join("run"),
            &dir.join("state"),
        ] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(
            pipewire_d.join("null.conf"),
            format!(
                "context.objects = [ {{ factory = adapter args = {{ factory.name = support.null-audio-sink node.name = \"{NULL_SINK}\" media.class = Audio/Sink audio.position = [ FL FR ] }} }} ]\n"
            ),
        )
        .unwrap();
        std::fs::write(
            wireplumber_d.join("rig.conf"),
            "wireplumber.profiles = { main = { hardware.audio = disabled hardware.bluetooth = disabled hardware.video-capture = disabled support.portal-permissionstore = disabled support.reserve-device = disabled support.dbus = disabled } }\n",
        )
        .unwrap();
        let mut rig = Self {
            dir,
            children: Vec::new(),
        };
        let pipewire = rig
            .command("pipewire")
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        rig.children.push(pipewire);
        for _ in 0..100 {
            if rig.run_dir().join("pipewire-0").exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let wireplumber = rig
            .command("wireplumber")
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        rig.children.push(wireplumber);
        rig.node_once(NULL_SINK, true);
        rig
    }

    fn run_dir(&self) -> PathBuf {
        self.dir.join("run")
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .env("XDG_RUNTIME_DIR", self.run_dir())
            .env("PIPEWIRE_RUNTIME_DIR", self.run_dir())
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .env_remove("PIPEWIRE_REMOTE")
            .env_remove("PULSE_SERVER")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .stdin(Stdio::null());
        command
    }

    fn objects(&self) -> Vec<Value> {
        let output = self.command("pw-dump").output().unwrap();
        serde_json::from_slice(&output.stdout).unwrap_or_default()
    }

    fn node_once(&self, name: &str, present: bool) -> Option<Value> {
        for _ in 0..100 {
            let found = self.objects().into_iter().find(|object| {
                object["type"] == "PipeWire:Interface:Node"
                    && object["info"]["props"]["node.name"] == name
            });
            if found.is_some() == present {
                return found;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("{name} never {}", if present { "came" } else { "went" });
    }
}

fn tone_file(path: &Path) {
    let frames = RATE * TONE_SECONDS;
    let data_len = u32::try_from(frames * 8).unwrap();
    let mut file = Vec::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data_len).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16_u32.to_le_bytes());
    file.extend_from_slice(&3_u16.to_le_bytes());
    file.extend_from_slice(&2_u16.to_le_bytes());
    file.extend_from_slice(&48_000_u32.to_le_bytes());
    file.extend_from_slice(&(48_000_u32 * 8).to_le_bytes());
    file.extend_from_slice(&8_u16.to_le_bytes());
    file.extend_from_slice(&32_u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&data_len.to_le_bytes());
    for frame in 0..frames {
        let sample = 0.3 * (std::f32::consts::TAU * TONE_HZ * frame as f32 / RATE as f32).sin();
        file.extend_from_slice(&sample.to_le_bytes());
        file.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, file).unwrap();
}

async fn hear_the_speaker(linked: &mut Linked) -> Vec<i64> {
    let mut leads = Vec::new();
    let mut streams = Vec::new();
    while leads.len() < 100 {
        let message = time::timeout(WAIT, next_message(linked)).await.unwrap();
        if let Some(AudioRecord::Speaker {
            stream,
            sequence,
            play_at_ns,
            opus,
        }) = AudioRecord::read(&message)
        {
            assert!(!opus.is_empty());
            streams.push((stream, sequence));
            let device_now = monotonic_ns() + DEVICE_AHEAD_NS;
            leads.push(i64::try_from(play_at_ns).unwrap() - i64::try_from(device_now).unwrap());
        }
        answer_a_ping(linked, &message).await;
    }
    assert!(streams.windows(2).all(|pair| pair[0].0 == pair[1].0));
    assert!(streams.windows(2).all(|pair| pair[1].1 > pair[0].1));
    leads.sort_unstable();
    leads
}

async fn together_members(rig: &PrivatePipeWire) -> usize {
    let count = || {
        rig.objects()
            .iter()
            .filter(|object| object["info"]["props"]["node.link-group"] == "mars-link.together")
            .count()
    };
    for _ in 0..50 {
        if count() == 2 {
            break;
        }
        time::sleep(Duration::from_millis(100)).await;
    }
    count()
}

async fn play_into_the_speaker(
    rig: &PrivatePipeWire,
    linked: &mut Linked,
    speaker: &str,
    tone: &Path,
) {
    tone_file(tone);
    let mut player = rig
        .command("pw-cat")
        .args(["--playback", "--target", speaker])
        .arg(tone)
        .spawn()
        .unwrap();
    let leads = hear_the_speaker(linked).await;
    player.kill().ok();
    player.wait().ok();
    let median_ms = leads[leads.len() / 2] / 1_000_000;
    assert!((40..=140).contains(&median_ms), "lead {median_ms} ms");
}

async fn record_from_the_microphone(
    rig: &PrivatePipeWire,
    proxy: &Proxy<'_>,
    linked: &mut Linked,
    microphone: &str,
    recorded: &Path,
) {
    let mut recorder = rig
        .command("pw-cat")
        .args(["--record", "--target", microphone, "--channels", "1"])
        .arg(recorded)
        .spawn()
        .unwrap();
    let asked = time::timeout(WAIT, next_packet(linked, "mars.audio.microphone"))
        .await
        .unwrap();
    assert_eq!(asked, json!({"on": true}));
    let state = json!({"speaker": "idle", "microphone": "recording", "outputLatencyMs": 25});
    send_packet(
        &mut linked.stream,
        &mut linked.session.sealer,
        "mars.audio.state",
        state,
    )
    .await;
    for sequence in 0..25 {
        let frame = AudioRecord::Microphone {
            stream: 1,
            sequence,
            opus: &SILENT_MONO_OPUS,
        };
        send_record(linked, &frame.message()).await;
        time::sleep(Duration::from_millis(20)).await;
    }
    sound_once(proxy, |rows| rows[0].5 == "recording").await;
    recorder.kill().ok();
    recorder.wait().ok();
    let released = time::timeout(WAIT, next_packet(linked, "mars.audio.microphone"))
        .await
        .unwrap();
    assert_eq!(released, json!({"on": false}));
}

async fn play_together(rig: &PrivatePipeWire, proxy: &Proxy<'_>, speaker: &str) {
    let picked = vec![speaker.to_owned(), NULL_SINK.to_owned()];
    let _: () = proxy
        .call("SetTogether", &(picked.clone(), "Tablet + Null"))
        .await
        .unwrap();
    let together: TogetherRow = proxy.call("Together", &()).await.unwrap();
    assert_eq!(together, (picked, "Tablet + Null".to_owned()));
    let made = rig.node_once("mars-link.together", true).unwrap();
    assert_eq!(made["info"]["props"]["node.description"], "Tablet + Null");
    assert_eq!(together_members(rig).await, 2);
    let _: () = proxy
        .call("SetTogether", &(Vec::<String>::new(), ""))
        .await
        .unwrap();
    rig.node_once("mars-link.together", false);
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "runs a private PipeWire and WirePlumber: cargo test -p mars-link --test sound -- --ignored"]
async fn sound_reaches_a_device_through_a_private_pipewire() {
    let rig = PrivatePipeWire::start();
    let (running, address) = start(Some(&rig.run_dir()));
    let proxy = link_proxy(&address).await;
    let mut linked = linked_device(&proxy).await;
    tell_sound_capabilities(&mut linked).await;
    let rows = sound_once(&proxy, |rows| {
        rows.first()
            .is_some_and(|row| row.3 == "ready" && row.5 == "ready")
    })
    .await;
    let (speaker, microphone) = (rows[0].2.clone(), rows[0].4.clone());
    let node = rig.node_once(&speaker, true).unwrap();
    assert_eq!(node["info"]["props"]["media.class"], "Audio/Sink");
    assert_eq!(
        node["info"]["props"]["node.description"],
        "Test tablet Speaker"
    );
    assert_eq!(
        node["info"]["props"]["mars-link.device"],
        linked.key.as_str()
    );
    let tone = running.state.with_extension("wav");
    play_into_the_speaker(&rig, &mut linked, &speaker, &tone).await;
    let recorded = running.state.with_extension("recorded.wav");
    record_from_the_microphone(&rig, &proxy, &mut linked, &microphone, &recorded).await;
    play_together(&rig, &proxy, &speaker).await;
    std::fs::remove_file(tone).ok();
    std::fs::remove_file(recorded).ok();
}
