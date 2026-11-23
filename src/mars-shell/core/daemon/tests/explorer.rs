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
        let path = format!("{}:/usr/bin:/bin", self.root.join("bin").display());
        let mut env = vec![
            ("HOME", self.root.to_str().unwrap()),
            ("PATH", path.as_str()),
        ];
        if let Some(bus) = bus {
            env.push(("DBUS_SESSION_BUS_ADDRESS", bus.address.as_str()));
        }
        Core::start_with(&["--modules", "explorer"], &env)
    }

    fn starts(&self) -> Vec<String> {
        calls(&self.root.join("bin"))
    }

    fn folder(&self) -> String {
        self.root.join("folder").to_str().unwrap().to_string()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let pids = fs::read_to_string(self.root.join("pids")).unwrap_or_default();
        for pid in pids.lines().filter_map(|pid| pid.parse::<i32>().ok()) {
            if let Some(pid) = rustix::process::Pid::from_raw(pid) {
                rustix::process::kill_process(pid, rustix::process::Signal::TERM).ok();
            }
        }
        common::remove_dir_if_present(&self.root);
    }
}

fn window_process(core: &Core) -> Client {
    let mut client = core.client(Role::Ctl);
    client.sub(&["explorer.events"]).unwrap().unwrap();
    client.call("explorer.ready", json!({})).unwrap().unwrap();
    client
}

fn next_show(client: &mut Client, within: Duration) -> Option<Value> {
    let deadline = std::time::Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let msg = client.recv_timeout(left).unwrap()?;
        if let FromCore::Ev { ev, data, .. } = msg
            && ev == "explorer.show"
        {
            return Some(data.into_owned());
        }
    }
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
fn requests_wait_for_the_window_process_and_are_dropped_after_five_seconds() {
    let home = Home::new("held");
    let core = home.core(None);
    let mut client = core.client(Role::Ctl);
    client
        .call("explorer.show", json!({"folders": ["/t"]}))
        .unwrap()
        .unwrap();
    eventually(SHORT_WAIT, || snap(&core.socket(), "explorer")["held"] == 1);
    eventually(LONG_WAIT + SHORT_WAIT, || {
        snap(&core.socket(), "explorer")["held"] == 0
    });
    let mut ui = window_process(&core);
    assert_eq!(next_show(&mut ui, QUIET), None);
    assert!(core.log().contains("1 requests dropped"));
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
