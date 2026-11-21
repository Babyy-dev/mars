#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::collections::HashMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use common::mpris::{Fake, State, TRACK, meta, meta_with_art};
use common::{Bus, BusKind, Core, LONG_WAIT, eventually, snap};
use mars_core_proto::client::Client;
use mars_core_proto::{FromCore, Role};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use zbus::zvariant::OwnedValue;

const DESPACITO_URL: &str = "https://www.youtube.com/watch?v=kJQP7kiw5Fk";
const DESPACITO_US: i64 = 282_000_000;

fn now(core: &Core) -> Value {
    snap(&core.socket(), "media.now")
}

fn despacito_playing() -> State {
    State {
        status: "Playing".into(),
        meta: meta("Despacito", "Luis Fonsi", DESPACITO_URL, DESPACITO_US),
        position: 10_000_000,
        calls: Vec::new(),
    }
}

fn hotel_california_playing() -> State {
    State {
        status: "Playing".into(),
        meta: meta(
            "Hotel California - 2013 Remaster",
            "Eagles",
            "",
            391_000_000,
        ),
        position: 0,
        calls: Vec::new(),
    }
}

struct FakeBin {
    dir: PathBuf,
}

impl FakeBin {
    fn new() -> FakeBin {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("mars-core-media-bin-{}-{number}", process::id()));
        common::remove_dir_if_present(&dir);
        fs::create_dir_all(&dir).unwrap();
        let shown = dir.display();
        common::logging_script(
            &dir,
            "cava",
            &format!(
                "echo $$ > {shown}/cava.pid\nwhile :; do echo '500;250;0;1000;1200;'; sleep 0.05; done\n"
            ),
        );
        common::logging_script(
            &dir,
            "pactl",
            &format!(
                "case \"$1\" in\n subscribe) exec tail -n +1 -f {shown}/pactl-events ;;\n -f) cat {shown}/sink-inputs.json ;;\nesac\n"
            ),
        );
        fs::write(dir.join("pactl-events"), "").unwrap();
        fs::write(dir.join("sink-inputs.json"), "[]").unwrap();
        FakeBin { dir }
    }

    fn path(&self) -> String {
        format!(
            "{}:{}",
            self.dir.display(),
            env::var("PATH").unwrap_or_default()
        )
    }

    fn calls(&self) -> Vec<String> {
        common::calls(&self.dir)
    }

    fn set_streams(&self, streams: &Value) {
        fs::write(self.dir.join("sink-inputs.json"), streams.to_string()).unwrap();
        let mut events = fs::OpenOptions::new()
            .append(true)
            .open(self.dir.join("pactl-events"))
            .unwrap();
        writeln!(events, "Event 'change' on sink-input #1").unwrap();
    }
}

impl Drop for FakeBin {
    fn drop(&mut self) {
        common::remove_dir_if_present(&self.dir);
    }
}

fn media_core(bus: &Bus, bin: &FakeBin) -> Core {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/http");
    Core::start_with(
        &["--modules", "media,osd"],
        &[
            ("DBUS_SESSION_BUS_ADDRESS", &bus.address),
            ("MARS_CORE_HTTP_REPLAY", fixtures.to_str().unwrap()),
            ("PATH", &bin.path()),
        ],
    )
}

fn choice_file(core: &Core) -> String {
    fs::read_to_string(core.socket().parent().unwrap().join("mars-media-player"))
        .unwrap_or_default()
}

fn playing_at_start_is_chosen(core: &Core) {
    eventually(LONG_WAIT, || now(core)["player"] == "fakeplayer.instance1");
    let shown = now(core);
    assert_eq!(
        (
            shown["title"].as_str(),
            shown["subtitle"].as_str(),
            shown["identity"].as_str()
        ),
        (Some("Despacito"), Some("Luis Fonsi"), Some("Zen"))
    );
    assert_eq!(
        (
            shown["status"].as_str(),
            shown["rate"].as_i64(),
            shown["length"].as_f64()
        ),
        (Some("Playing"), Some(1), Some(282.0))
    );
    assert!(
        (shown["position"].as_f64().unwrap() - 10.0).abs() < 1.0,
        "{shown}"
    );
    assert_eq!(
        shown["can"],
        json!({"play": true, "pause": true, "next": false, "previous": false, "seek": true})
    );
    assert_eq!(
        choice_file(core),
        "fakeplayer.instance1",
        "current() writes the choice, in the core's own dir"
    );
}

fn newly_playing_is_shown(core: &Core) {
    eventually(LONG_WAIT, || now(core)["player"] == "spotify");
    let tabs = snap(&core.socket(), "media.players");
    assert_eq!(tabs.as_array().unwrap().len(), 2);
    assert_eq!(now(core)["title"], "Hotel California - 2013 Remaster");
}

fn paused_stays_shown(core: &Core) {
    eventually(LONG_WAIT, || now(core)["status"] == "Paused");
    assert_eq!(
        (now(core)["player"].as_str(), now(core)["rate"].as_i64()),
        (Some("spotify"), Some(0))
    );
}

fn playing_again_from_where_it_was_sought(core: &Core) {
    eventually(LONG_WAIT, || now(core)["player"] == "fakeplayer.instance1");
    assert!(
        now(core)["position"].as_f64().unwrap() >= 99.0,
        "{}",
        now(core)
    );
}

fn new_track_relabels_the_bar(core: &Core) {
    eventually(LONG_WAIT, || {
        now(core)["bar_label"] == "Despacito ft. Daddy Yankee · Luis Fonsi"
    });
    assert_eq!(now(core)["title"], "Despacito ft. Daddy Yankee");
}

fn lyrics_follow_the_panel(core: &Core, ui: &mut Client) {
    ui.call("ui.shown", json!({"surfaces": ["media"]}))
        .unwrap()
        .unwrap();
    eventually(Duration::from_secs(10), || {
        snap(&core.socket(), "media.lyrics")["state"] == "synced"
    });
    let lyrics = snap(&core.socket(), "media.lyrics");
    assert!(lyrics["lines"].as_array().unwrap().len() > 20, "{lyrics}");
    assert_eq!(lyrics["source"], "LRCLIB");
}

fn act(ui: &mut Client, verb: &str, args: Value) {
    ui.call(verb, args).unwrap().unwrap();
}

fn controls_reach_the_shown_player(ui: &mut Client, shown: &Fake) {
    act(ui, "media.control", json!({"cmd": "play-pause"}));
    act(ui, "media.control", json!({"cmd": "next"}));
    act(ui, "media.control", json!({"cmd": "next"}));
    act(
        ui,
        "media.control",
        json!({"cmd": "previous", "debounce": false}),
    );
    assert_eq!(shown.calls(), ["PlayPause", "Next", "Previous"]);
    let wrong = ui.call("media.control", json!({"cmd": "eject"})).unwrap();
    assert_eq!(wrong.unwrap_err().code, "bad_request");
}

fn seeking_moves_the_player_and_the_clock(core: &Core, ui: &mut Client, shown: &Fake) {
    act(ui, "media.seek", json!({"pos": 42.5}));
    assert_eq!(
        shown.calls().last().unwrap(),
        &format!("SetPosition {TRACK} 42500000")
    );
    let position = now(core)["position"].as_f64().unwrap();
    assert!((position - 42.5).abs() < 1.0, "{position}");
}

fn picking_a_tab_switches_the_player(core: &Core, ui: &mut Client) {
    act(ui, "media.pick", json!({"player": "spotify"}));
    assert_eq!(now(core)["player"], "spotify");
    assert_eq!(choice_file(core), "spotify");
    act(ui, "media.pick", json!({"player": "fakeplayer.instance1"}));
    assert_eq!(now(core)["player"], "fakeplayer.instance1");
    let gone = ui.call("media.pick", json!({"player": "nobody"})).unwrap();
    assert_eq!(gone.unwrap_err().code, "not_found");
}

fn first_line_at(core: &Core) -> f64 {
    snap(&core.socket(), "media.lyrics")["lines"][0]["t"]
        .as_f64()
        .unwrap()
}

fn lyrics_shift_is_kept_and_told(core: &Core, ui: &mut Client) {
    eventually(Duration::from_secs(10), || {
        snap(&core.socket(), "media.lyrics")["state"] == "synced"
    });
    let before = first_line_at(core);
    act(ui, "media.shift", json!({"by": 1}));
    let lyrics = snap(&core.socket(), "media.lyrics");
    assert_eq!(
        (lyrics["shift"].clone(), lyrics["caption"].clone()),
        (json!(0.5), json!("Lyrics 0.5 s later"))
    );
    assert!((first_line_at(core) - before - 0.5).abs() < 1e-9);
    let saved: Value =
        serde_json::from_str(&fs::read_to_string(core.dir.join("mars-media-offset.json")).unwrap())
            .unwrap();
    assert_eq!(
        (saved["key"].clone(), saved["offset"].clone()),
        (lyrics["key"].clone(), json!(0.5))
    );
    act(ui, "media.shift", json!({"by": -2}));
    let lyrics = snap(&core.socket(), "media.lyrics");
    assert_eq!(lyrics["caption"], "Lyrics 0.5 s earlier");
    act(ui, "media.mark_line", json!({"index": 0}));
    let marked = snap(&core.socket(), "media.lyrics");
    assert!(
        marked["caption_seq"].as_i64() > lyrics["caption_seq"].as_i64(),
        "{marked}"
    );
}

fn osd_keys_skip_with_a_popup(ui: &mut Client, shown: &Fake) {
    ui.sub(&["osd"]).unwrap().unwrap();
    act(ui, "osd.player", json!({"cmd": "next"}));
    act(ui, "osd.player", json!({"cmd": "next"}));
    let skips = shown.calls().iter().filter(|c| *c == "Next").count();
    assert_eq!(skips, 3, "{:?}", shown.calls());
    let popup = common::until(ui, LONG_WAIT, |m| matches!(m, FromCore::Ev { .. }));
    let FromCore::Ev { data, .. } = popup else {
        unreachable!()
    };
    assert_eq!(
        data.into_owned(),
        json!({"kind": "message", "icon": "media-skip-forward-symbolic", "text": "Next"})
    );
}

#[test]
fn players_come_play_pause_and_go() {
    let bus = Bus::start(BusKind::Session);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let first = rt.block_on(Fake::start(
        &bus.address,
        "fakeplayer.instance1",
        "Mozilla zen",
        despacito_playing(),
    ));
    let bin = FakeBin::new();
    let core = media_core(&bus, &bin);
    playing_at_start_is_chosen(&core);

    let second = rt.block_on(Fake::start(
        &bus.address,
        "spotify",
        "Spotify",
        hotel_california_playing(),
    ));
    newly_playing_is_shown(&core);
    rt.block_on(second.set_status("Paused"));
    paused_stays_shown(&core);

    rt.block_on(first.seek(100_000_000));
    rt.block_on(first.set_status("Playing"));
    playing_again_from_where_it_was_sought(&core);

    rt.block_on(first.set_meta(meta(
        "Luis Fonsi - Despacito ft. Daddy Yankee",
        "LuisFonsiVEVO",
        DESPACITO_URL,
        DESPACITO_US,
    )));
    new_track_relabels_the_bar(&core);

    let mut ui = core.client(Role::Ui);
    lyrics_follow_the_panel(&core, &mut ui);
    controls_reach_the_shown_player(&mut ui, &first);
    seeking_moves_the_player_and_the_clock(&core, &mut ui, &first);
    picking_a_tab_switches_the_player(&core, &mut ui);
    lyrics_shift_is_kept_and_told(&core, &mut ui);
    osd_keys_skip_with_a_popup(&mut ui, &first);

    drop(rt.block_on(async { first.conn.close().await }));
    eventually(LONG_WAIT, || now(&core)["player"] == "spotify");
    drop(second);
    eventually(LONG_WAIT, || now(&core)["player"].is_null());
    drop(core);
    drop(rt);
}

#[test]
fn missing_lyrics_are_asked_again_on_retry() {
    let bus = Bus::start(BusKind::Session);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let player = rt.block_on(Fake::start(
        &bus.address,
        "fakeplayer.instance1",
        "Mozilla zen",
        despacito_playing(),
    ));
    let offline = env::temp_dir().join(format!("mars-core-media-retry-{}", process::id()));
    fs::remove_dir_all(&offline).ok();
    fs::create_dir_all(&offline).unwrap();
    let bin = FakeBin::new();
    let core = Core::start_with(
        &["--modules", "media"],
        &[
            ("DBUS_SESSION_BUS_ADDRESS", &bus.address),
            ("MARS_CORE_HTTP_REPLAY", offline.to_str().unwrap()),
            ("PATH", &bin.path()),
        ],
    );
    eventually(LONG_WAIT, || now(&core)["player"] == "fakeplayer.instance1");
    let mut ui = core.client(Role::Ui);
    act(&mut ui, "ui.shown", json!({"surfaces": ["media"]}));
    let lyrics_state = || snap(&core.socket(), "media.lyrics")["state"].clone();
    eventually(LONG_WAIT, || lyrics_state() == "missing");
    let recorded = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/http");
    for answer in fs::read_dir(recorded).unwrap() {
        let answer = answer.unwrap().path();
        fs::copy(&answer, offline.join(answer.file_name().unwrap())).unwrap();
    }
    act(&mut ui, "media.lyrics_retry", json!({}));
    eventually(Duration::from_secs(10), || lyrics_state() == "synced");
    drop(core);
    drop(player);
    drop(rt);
    fs::remove_dir_all(&offline).ok();
}

#[test]
fn a_playing_tracks_lyrics_are_ready_before_the_panel_opens() {
    let bus = Bus::start(BusKind::Session);
    let rt = runtime();
    let player = rt.block_on(Fake::start(
        &bus.address,
        "fakeplayer.instance1",
        "Mozilla zen",
        despacito_playing(),
    ));
    let bin = FakeBin::new();
    let core = media_core(&bus, &bin);
    eventually(Duration::from_secs(10), || {
        snap(&core.socket(), "media.lyrics")["state"] == "synced"
    });
    drop(core);
    drop(player);
    drop(rt);
}

fn playing(meta: HashMap<String, OwnedValue>) -> State {
    State {
        status: "Playing".into(),
        meta,
        position: 0,
        calls: Vec::new(),
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap()
}

fn panel_shown(core: &Core, surfaces: &[&str]) -> Client {
    let mut ui = core.client(Role::Ui);
    act(&mut ui, "ui.shown", json!({ "surfaces": surfaces }));
    ui
}

fn next_levels(listener: &mut Client) -> Vec<f64> {
    let msg = common::until(
        listener,
        LONG_WAIT,
        |m| matches!(m, FromCore::Val { topic, .. } if topic == "media.wave"),
    );
    let FromCore::Val { data, .. } = msg else {
        unreachable!()
    };
    serde_json::from_value(data.into_owned()).unwrap()
}

fn silence_after(listener: &mut Client) {
    while next_levels(listener).iter().any(|level| *level != 0.0) {}
}

fn running(pid: &str) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        stat.rsplit_once(") ")
            .is_some_and(|(_, rest)| !rest.starts_with('Z'))
    })
}

fn cava_runs(bin: &FakeBin) -> usize {
    bin.calls()
        .iter()
        .filter(|c| c.starts_with("cava "))
        .count()
}

#[test]
fn the_wave_follows_the_panel_while_the_track_plays() {
    let bus = Bus::start(BusKind::Session);
    let rt = runtime();
    let player = rt.block_on(Fake::start(
        &bus.address,
        "fakeplayer.instance1",
        "Mozilla zen",
        despacito_playing(),
    ));
    let bin = FakeBin::new();
    let core = media_core(&bus, &bin);
    eventually(LONG_WAIT, || now(&core)["player"] == "fakeplayer.instance1");
    let mut listener = core.client(Role::Ctl);
    listener.sub(&["media.wave"]).unwrap().unwrap();
    assert_eq!(cava_runs(&bin), 0, "no cava while nothing shows the wave");

    let mut ui = panel_shown(&core, &["media"]);
    let lifted: Vec<f64> = [500_u32, 250, 0, 1000, 1200]
        .iter()
        .map(|v| (f64::from((*v).min(1000)) / 1000.0).powf(0.65))
        .collect();
    assert_eq!(next_levels(&mut listener), lifted);
    let config = core.dir.join("mars-media-cava.conf");
    assert!(
        bin.calls()
            .contains(&format!("cava -p {}", config.display()))
    );
    let written = fs::read_to_string(&config).unwrap();
    assert!(
        written.contains("bars = 5") && written.contains("framerate = 20"),
        "{written}"
    );

    let cava = fs::read_to_string(bin.dir.join("cava.pid")).unwrap();
    rt.block_on(player.set_status("Paused"));
    silence_after(&mut listener);
    eventually(LONG_WAIT, || !running(cava.trim()));

    rt.block_on(player.set_status("Playing"));
    assert_eq!(next_levels(&mut listener), lifted);
    assert_eq!(cava_runs(&bin), 2);
    act(&mut ui, "ui.shown", json!({"surfaces": []}));
    silence_after(&mut listener);
    drop(core);
    drop(player);
    drop(rt);
}

fn tabs(core: &Core) -> Vec<Value> {
    snap(&core.socket(), "media.players")
        .as_array()
        .unwrap()
        .clone()
}

fn sink_input(serial: u32, name: &str, corked: bool) -> Value {
    json!({"index": serial, "corked": corked, "properties": {
        "application.process.id": process::id().to_string(),
        "object.serial": serial.to_string(),
        "media.name": name,
    }})
}

fn peeking_shows_the_source(core: &Core, ui: &mut Client) {
    act(ui, "media.pick", json!({"player": "stream:9"}));
    let peeked = now(core);
    assert_eq!(
        (
            &peeked["hidden"],
            &peeked["title"],
            &peeked["subtitle"],
            &peeked["can"]["play"]
        ),
        (
            &json!(true),
            &json!("Lo-fi beats"),
            &json!("Firefox"),
            &json!(false)
        )
    );
    assert_eq!(
        peeked["bar_label"], "Despacito · Luis Fonsi",
        "the bar stays on the player"
    );
    assert_eq!(tabs(core)[1]["active"], true);
    let gone = ui
        .call("media.pick", json!({"player": "stream:77"}))
        .unwrap();
    assert_eq!(gone.unwrap_err().code, "not_found");
}

#[test]
fn a_browsers_other_tabs_are_hidden_sources_to_peek_at() {
    let bus = Bus::start(BusKind::Session);
    let rt = runtime();
    let player = rt.block_on(Fake::start(
        &bus.address,
        "firefox.instance_1_2",
        "Mozilla Firefox",
        playing(meta("Despacito", "Luis Fonsi", DESPACITO_URL, DESPACITO_US)),
    ));
    let bin = FakeBin::new();
    bin.set_streams(&json!([
        sink_input(5, "Despacito - YouTube", false),
        sink_input(9, "(3) Lo-fi beats - YouTube", false),
        sink_input(11, "Paused tab - YouTube", true),
    ]));
    let core = media_core(&bus, &bin);
    eventually(LONG_WAIT, || now(&core)["player"] == "firefox.instance_1_2");
    assert!(bin.calls().is_empty(), "pactl waits for the panel");

    let mut ui = panel_shown(&core, &["media"]);
    eventually(LONG_WAIT, || tabs(&core).len() == 2);
    assert_eq!(
        tabs(&core)[1],
        json!({"id": "stream:9", "identity": "Firefox", "title": "Lo-fi beats", "tab": "Lo-fi beats",
               "active": false, "hidden_of": "firefox.instance_1_2"})
    );

    peeking_shows_the_source(&core, &mut ui);

    bin.set_streams(&json!([sink_input(5, "Despacito - YouTube", false)]));
    eventually(LONG_WAIT, || tabs(&core).len() == 1);
    assert_eq!(now(&core)["hidden"], false);
    let calls = bin.calls();
    assert!(calls.contains(&"pactl subscribe".to_string()), "{calls:?}");
    assert!(
        calls.contains(&"pactl -f json list sink-inputs".to_string()),
        "{calls:?}"
    );
    drop(core);
    drop(player);
    drop(rt);
}

struct CoverServer {
    port: u16,
    asked: Arc<Mutex<Vec<String>>>,
}

fn answer(mut stream: TcpStream, image: &[u8], asked: &Mutex<Vec<String>>) {
    let mut request = String::new();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    while reader.read_line(&mut request).unwrap() > 2 && !request.ends_with("\r\n\r\n") {}
    let path = request.split_whitespace().nth(1).unwrap_or("").to_string();
    let found = path.ends_with("/mqdefault.jpg");
    asked.lock().unwrap().push(path);
    let (status, body) = if found {
        ("200 OK", image)
    } else {
        ("404 Not Found", &[][..])
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
}

fn serve_covers(image: Vec<u8>) -> CoverServer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            answer(stream, &image, &log);
        }
    });
    CoverServer { port, asked }
}

fn golden_cover(name: &str) -> (Vec<u8>, Value) {
    let goldens = Path::new(env!("CARGO_MANIFEST_DIR")).join("../goldens/media_panel.jsonl");
    let case: Value = fs::read_to_string(goldens)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|case| case["case"] == "accent" && case["name"] == name)
        .unwrap();
    let hex = case["image"].as_str().unwrap();
    let image = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect();
    (image, json!({"dark": case["dark"], "light": case["light"]}))
}

fn sha1_hex(text: &str) -> String {
    let mut hex = String::new();
    for byte in Sha1::digest(text.as_bytes()) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

#[test]
fn web_covers_download_while_shown_and_colour_the_accent() {
    let (image, accent) = golden_cover("bands");
    let server = serve_covers(image.clone());
    let base = format!("http://127.0.0.1:{}/", server.port);
    let art = format!("{base}vi/abc/maxresdefault.jpg");
    let bus = Bus::start(BusKind::Session);
    let rt = runtime();
    let player = rt.block_on(Fake::start(
        &bus.address,
        "spotify",
        "Spotify",
        playing(meta_with_art("Song One", "Someone", 200_000_000, &art)),
    ));
    let bin = FakeBin::new();
    let core = Core::start_with(
        &["--modules", "media"],
        &[
            ("DBUS_SESSION_BUS_ADDRESS", &bus.address),
            ("PATH", &bin.path()),
            ("MARS_CORE_COVER_URLS", &base),
        ],
    );
    eventually(LONG_WAIT, || now(&core)["player"] == "spotify");
    assert!(now(&core)["art"].is_null());
    assert!(
        server.asked.lock().unwrap().is_empty(),
        "nothing fetched while nothing shows it"
    );

    let _ui = panel_shown(&core, &["media"]);
    eventually(LONG_WAIT, || now(&core)["accent"] == accent);
    let file = core.dir.join("cache/mars-media").join(sha1_hex(&art));
    assert_eq!(now(&core)["art"], json!(file.to_str().unwrap()));
    assert_eq!(fs::read(&file).unwrap(), image);
    assert_eq!(
        *server.asked.lock().unwrap(),
        ["/vi/abc/maxresdefault.jpg", "/vi/abc/mqdefault.jpg"]
    );
    drop(core);
    drop(player);
    drop(rt);
}

#[test]
fn the_lyrics_pref_is_kept_in_media_json() {
    let bus = Bus::start(BusKind::Session);
    let bin = FakeBin::new();
    let mut core = Core::start_with(
        &["--modules", "media"],
        &[
            ("DBUS_SESSION_BUS_ADDRESS", &bus.address),
            ("PATH", &bin.path()),
        ],
    );
    eventually(LONG_WAIT, || {
        now(&core)["status"].is_null() && now(&core).get("title").is_some()
    });
    let mut ui = core.client(Role::Ui);
    act(
        &mut ui,
        "ui.pref.set",
        json!({"key": "media.lyrics_open", "value": true}),
    );
    act(
        &mut ui,
        "ui.pref.set",
        json!({"key": "power.details_open", "value": true}),
    );
    let file = core.dir.join("state/mars/media.json");
    let saved = || {
        fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    };
    eventually(LONG_WAIT, || saved() == Some(json!({"lyrics_open": true})));

    drop(ui);
    core.stop();
    fs::write(&file, r#"{"lyrics_open": false, "seen": 3}"#).unwrap();
    core.restart();
    eventually(LONG_WAIT, || {
        snap(&core.socket(), "ui.prefs") == json!({"media.lyrics_open": false, "media.seen": 3})
    });
}
