#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{Bus, BusKind, Core, LONG_WAIT, SHORT_WAIT, calls, eventually, logging_script, snap};
use mars_core_proto::client::Client;
use mars_core_proto::{FromCore, Role};
use serde_json::{Value, json};

const DEV_NAME: &str = "org.mars.DevFileManager1";
const PATH: &str = "/org/freedesktop/FileManager1";
const IFACE: &str = "org.freedesktop.FileManager1";
const QUIET: Duration = Duration::from_millis(300);

struct Home {
    root: PathBuf,
}

impl Home {
    fn new(name: &str) -> Home {
        let root =
            std::env::temp_dir().join(format!("mars-core-explorer-{}-{name}", std::process::id()));
        common::remove_dir_if_present(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("folder")).unwrap();
        let pids = root.join("pids");
        logging_script(
            &root.join("bin"),
            "mars-ui",
            &format!("echo $$ >> {}\nexec sleep 20", pids.display()),
        );
        Home { root }
    }

    fn core(&self, bus: Option<&Bus>) -> Core {
        self.core_with("explorer", bus)
    }

    fn core_with(&self, modules: &str, bus: Option<&Bus>) -> Core {
        self.core_with_args(&["--modules", modules], bus)
    }

    fn core_with_args(&self, args: &[&str], bus: Option<&Bus>) -> Core {
        let path = format!("{}:/usr/bin:/bin", self.root.join("bin").display());
        let mut env = vec![
            ("HOME", self.root.to_str().unwrap()),
            ("PATH", path.as_str()),
        ];
        if let Some(bus) = bus {
            env.push(("DBUS_SESSION_BUS_ADDRESS", bus.address.as_str()));
        }
        Core::start_with(args, &env)
    }

    fn starts(&self) -> Vec<String> {
        calls(&self.root.join("bin"))
    }

    fn started_pids(&self) -> Vec<i32> {
        fs::read_to_string(self.root.join("pids"))
            .unwrap_or_default()
            .lines()
            .filter_map(|pid| pid.parse().ok())
            .collect()
    }

    fn folder(&self) -> String {
        self.root.join("folder").to_str().unwrap().to_string()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        for pid in self.started_pids() {
            terminate(pid);
        }
        common::remove_dir_if_present(&self.root);
    }
}

fn terminate(pid: i32) {
    if let Some(pid) = rustix::process::Pid::from_raw(pid) {
        rustix::process::kill_process(pid, rustix::process::Signal::TERM).ok();
    }
}

fn window_process(core: &Core) -> Client {
    let mut client = core.client(Role::Ctl);
    client.sub(&["explorer.events"]).unwrap().unwrap();
    client.call("explorer.ready", json!({})).unwrap().unwrap();
    client
}

fn next_event(client: &mut Client, name: &str, within: Duration) -> Option<Value> {
    let deadline = std::time::Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let msg = client.recv_timeout(left).unwrap()?;
        if let FromCore::Ev { ev, data, .. } = msg
            && ev == name
        {
            return Some(data.into_owned());
        }
    }
}

fn next_show(client: &mut Client, within: Duration) -> Option<Value> {
    next_event(client, "explorer.show", within)
}

fn front_door(core: &Core, words: &[&str]) {
    UnixDatagram::unbound()
        .unwrap()
        .send_to(words.join("\0").as_bytes(), core.front())
        .unwrap();
}

fn show_items(bus: &Bus, uris: &[&str], startup_id: &str) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let conn = zbus::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .build()
            .await
            .unwrap();
        let proxy = zbus::Proxy::new(&conn, DEV_NAME, PATH, IFACE)
            .await
            .unwrap();
        let () = proxy.call("ShowItems", &(uris, startup_id)).await.unwrap();
    });
}

#[test]
fn show_items_on_the_bus_starts_the_window_process_and_reveals_the_files() {
    let bus = Bus::start(BusKind::Session);
    let home = Home::new("bus");
    let core = home.core(Some(&bus));
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "explorer")["owned"] == true
    });
    assert_eq!(snap(&core.socket(), "explorer")["name"], DEV_NAME);

    show_items(&bus, &["file:///t/a%3Bb", "sftp://x/y"], "token-1");
    eventually(SHORT_WAIT, || home.starts().len() == 1);
    assert!(home.starts()[0].contains("--app files --profile dev --socket"));

    let mut ui = window_process(&core);
    let shown = next_show(&mut ui, SHORT_WAIT).unwrap();
    assert_eq!(
        shown,
        json!({"folders": [], "items": ["/t/a;b"], "properties": [], "token": "token-1"})
    );

    show_items(&bus, &["file:///t/c"], "");
    assert_eq!(
        next_show(&mut ui, SHORT_WAIT).unwrap()["items"],
        json!(["/t/c"])
    );
    assert_eq!(home.starts().len(), 1, "one process for every window");
}

#[test]
fn requests_wait_for_a_slow_window_process_for_as_long_as_it_runs() {
    let home = Home::new("held");
    let core = home.core(None);
    let mut client = core.client(Role::Ctl);
    client
        .call("explorer.show", json!({"folders": ["/t"]}))
        .unwrap()
        .unwrap();
    eventually(SHORT_WAIT, || snap(&core.socket(), "explorer")["held"] == 1);
    std::thread::sleep(LONG_WAIT + SHORT_WAIT);
    assert_eq!(snap(&core.socket(), "explorer")["held"], 1);

    let mut ui = window_process(&core);
    assert_eq!(
        next_show(&mut ui, SHORT_WAIT).unwrap()["folders"],
        json!(["/t"])
    );
    assert_eq!(home.starts().len(), 1);
}

#[test]
fn a_slow_window_process_gets_only_the_newest_sixteen_requests() {
    let home = Home::new("held-limit");
    let core = home.core(None);
    let mut client = core.client(Role::Ctl);
    for n in 0..20 {
        client
            .call("explorer.show", json!({"folders": [format!("/t{n}")]}))
            .unwrap()
            .unwrap();
    }
    assert_eq!(snap(&core.socket(), "explorer")["held"], 16);

    let mut ui = window_process(&core);
    let shown: Vec<Value> = (0..16)
        .map(|_| next_show(&mut ui, SHORT_WAIT).unwrap()["folders"][0].clone())
        .collect();
    let newest: Vec<Value> = (4..20).map(|n| json!(format!("/t{n}"))).collect();
    assert_eq!(shown, newest);
    assert!(next_show(&mut ui, QUIET).is_none());
}

#[test]
fn a_window_process_that_ends_before_it_is_ready_drops_its_requests_and_is_not_started_again() {
    let home = Home::new("never-ready");
    let core = home.core(None);
    let mut client = core.client(Role::Ctl);
    client
        .call("explorer.show", json!({"folders": ["/t"]}))
        .unwrap()
        .unwrap();
    eventually(SHORT_WAIT, || home.started_pids().len() == 1);
    terminate(home.started_pids()[0]);

    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "explorer")["running"] == false
    });
    assert_eq!(snap(&core.socket(), "explorer")["held"], 0);
    assert!(
        core.log()
            .contains("ended before it was ready: 1 requests dropped")
    );
    std::thread::sleep(QUIET);
    assert_eq!(home.starts().len(), 1);
}

#[test]
fn a_dev_core_with_the_explorer_allowed_still_asks_for_the_dev_name() {
    let bus = Bus::start(BusKind::Session);
    let home = Home::new("allowed");
    let core = home.core_with_args(
        &["--modules", "explorer", "--allow", "explorer"],
        Some(&bus),
    );
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "explorer")["owned"] == true
    });
    assert_eq!(snap(&core.socket(), "explorer")["name"], DEV_NAME);
}

struct Taker {
    _connection: zbus::Connection,
    _runtime: tokio::runtime::Runtime,
}

fn take_name(bus: &Bus) -> Taker {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let connection = runtime.block_on(async {
        let connection = zbus::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .build()
            .await
            .unwrap();
        let flags =
            zbus::fdo::RequestNameFlags::ReplaceExisting | zbus::fdo::RequestNameFlags::DoNotQueue;
        let reply = connection
            .request_name_with_flags(DEV_NAME, flags)
            .await
            .unwrap();
        assert_eq!(reply, zbus::fdo::RequestNameReply::PrimaryOwner);
        connection
    });
    Taker {
        _connection: connection,
        _runtime: runtime,
    }
}

#[test]
fn a_name_taken_by_another_file_manager_comes_back_when_it_leaves() {
    let bus = Bus::start(BusKind::Session);
    let home = Home::new("name-back");
    let core = home.core(Some(&bus));
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "explorer")["owned"] == true
    });

    let taker = take_name(&bus);
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "explorer")["owned"] == false
    });
    drop(taker);
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "explorer")["owned"] == true
    });

    show_items(&bus, &["file:///t/a"], "");
    eventually(SHORT_WAIT, || home.starts().len() == 1);
}

#[test]
fn the_front_door_opens_folders_and_the_last_folder_used() {
    let home = Home::new("front");
    let core = home.core(None);
    front_door(
        &core,
        &["open", "explorer", "/t", "relative", "--select", "/t/a"],
    );
    eventually(SHORT_WAIT, || home.starts().len() == 1);
    let mut ui = window_process(&core);
    assert_eq!(
        next_show(&mut ui, SHORT_WAIT).unwrap(),
        json!({"folders": ["/t"], "items": ["/t/a"], "properties": []})
    );

    front_door(&core, &["open", "explorer"]);
    assert_eq!(
        next_show(&mut ui, SHORT_WAIT).unwrap()["folders"],
        json!([home.root.to_str().unwrap()]),
        "Home before any folder was used"
    );

    ui.call("explorer.went", json!({"folder": home.folder()}))
        .unwrap()
        .unwrap();
    eventually(SHORT_WAIT, || {
        last_folder(&core.dir).as_deref() == Some(&*format!("{}\n", home.folder()))
    });
    front_door(&core, &["open", "explorer"]);
    assert_eq!(
        next_show(&mut ui, SHORT_WAIT).unwrap()["folders"],
        json!([home.folder()])
    );
}

fn last_folder(core_dir: &Path) -> Option<String> {
    fs::read_to_string(core_dir.join("state/mars/explorer-folder")).ok()
}

#[test]
fn files_offered_by_a_leaving_window_process_go_to_the_shell_to_keep() {
    let home = Home::new("offer");
    let core = home.core(None);
    let mut shell = core.client(Role::Ui);
    shell.sub(&["ui"]).unwrap().unwrap();
    let mut window = window_process(&core);
    let offer = json!({
        "types": {"text/uri-list": "file:///t/a\r\n", "x-special/gnome-copied-files": "cut\nfile:///t/a"},
        "image": "",
        "mark": "4f2a-9c",
    });

    window.call("explorer.leaving", json!({})).unwrap().unwrap();
    assert_eq!(next_event(&mut shell, "ui.keep_files", QUIET), None);

    window
        .call("explorer.leaving", json!({"offer": offer}))
        .unwrap()
        .unwrap();
    assert_eq!(
        next_event(&mut shell, "ui.keep_files", SHORT_WAIT),
        Some(offer)
    );

    let picture = home.root.join("folder/a.png");
    fs::write(&picture, "png").unwrap();
    for (image, kept) in [
        (picture.to_str().unwrap(), picture.to_str().unwrap()),
        ("/dev/zero", ""),
    ] {
        let offer =
            json!({"types": {"text/uri-list": "file:///t/a\r\n"}, "image": image, "mark": "m"});
        window
            .call("explorer.leaving", json!({"offer": offer}))
            .unwrap()
            .unwrap();
        assert_eq!(
            next_event(&mut shell, "ui.keep_files", SHORT_WAIT).unwrap()["image"],
            kept,
            "{image}"
        );
    }

    for broken in [
        json!({"types": {}, "mark": "m"}),
        json!({"types": {"text/html": "<b>a</b>"}, "mark": "m"}),
        json!({"types": {"text/uri-list": "file:///t/a\r\n"}}),
    ] {
        let refused = window
            .call("explorer.leaving", json!({"offer": broken}))
            .unwrap()
            .unwrap_err();
        assert_eq!(refused.code, "bad_request");
    }
    assert_eq!(snap(&core.socket(), "explorer")["ready"], false);
    assert_eq!(next_event(&mut shell, "ui.keep_files", QUIET), None);
}

#[test]
fn a_cut_pasted_by_a_window_process_that_dies_mid_move_is_dropped_once_moved() {
    let home = Home::new("pasting");
    let core = home.core_with("explorer,fileops", None);
    let mut shell = core.client(Role::Ui);
    shell.sub(&["ui"]).unwrap().unwrap();
    let mut window = window_process(&core);
    let into = home.root.join("into");
    fs::create_dir_all(&into).unwrap();
    let moved = home.root.join("folder/a.txt");
    fs::write(&moved, "a").unwrap();
    let cut = json!({"x-special/gnome-copied-files": format!("cut\nfile://{}", moved.display())});

    let started = window
        .call("fileops.move", json!({"sources": [moved], "into": into}))
        .unwrap()
        .unwrap();
    for job in [started["job"].as_str().unwrap(), "gone"] {
        window
            .call("explorer.pasting", json!({"job": job, "types": cut}))
            .unwrap()
            .unwrap();
    }
    drop(window);

    assert_eq!(
        next_event(&mut shell, "ui.drop_files", LONG_WAIT),
        Some(json!({"types": cut}))
    );
    assert!(into.join("a.txt").exists());
    assert_eq!(next_event(&mut shell, "ui.drop_files", QUIET), None);
}
