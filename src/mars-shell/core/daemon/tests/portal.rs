#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use common::{Bus, BusKind, Core, SHORT_WAIT, eventually, snap};
use futures_util::StreamExt;
use mars_core_proto::Role;
use serde_json::json;
use zbus::zvariant::OwnedValue;

const NAME: &str = "org.freedesktop.impl.portal.desktop.mars";
const PATH: &str = "/org/freedesktop/portal/desktop";
const IFACE: &str = "org.freedesktop.impl.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const KEY: &str = "reduced-motion";
const QUIET: Duration = Duration::from_millis(300);

type AllSettings = HashMap<String, HashMap<String, OwnedValue>>;

fn config_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mars-core-portal-{}-{name}", std::process::id()));
    common::remove_dir_if_present(&dir);
    fs::create_dir_all(dir.join("mars/theme")).unwrap();
    fs::write(
        dir.join("mars/theme/gtk4.css"),
        "@define-color bg #2E3440;\n",
    )
    .unwrap();
    dir
}

async fn next_change(signals: &mut zbus::MessageStream) -> Option<(String, String, u32)> {
    let message = tokio::time::timeout(QUIET, signals.next())
        .await
        .ok()??
        .ok()?;
    let (namespace, key, value): (String, String, OwnedValue) =
        message.body().deserialize().ok()?;
    Some((namespace, key, u32::try_from(value).ok()?))
}

struct Served {
    _bus: Bus,
    config: PathBuf,
    core: Core,
    rt: tokio::runtime::Runtime,
    conn: zbus::Connection,
}

impl Served {
    fn start(name: &str) -> Served {
        let bus = Bus::start(BusKind::Session);
        let config = config_dir(name);
        let core = Core::start_with(
            &["--modules", "portal", "--allow", "portal"],
            &[
                ("DBUS_SESSION_BUS_ADDRESS", bus.address.as_str()),
                ("XDG_CONFIG_HOME", config.to_str().unwrap()),
            ],
        );
        eventually(SHORT_WAIT, || {
            snap(&core.socket(), "portal")["owned"] == true
        });
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let conn = rt.block_on(async {
            zbus::connection::Builder::address(bus.address.as_str())
                .unwrap()
                .build()
                .await
                .unwrap()
        });
        Served {
            _bus: bus,
            config,
            core,
            rt,
            conn,
        }
    }

    fn proxy(&self) -> zbus::Proxy<'static> {
        self.rt
            .block_on(zbus::Proxy::new(&self.conn, NAME, PATH, IFACE))
            .unwrap()
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        common::remove_dir_if_present(&self.config);
    }
}

#[test]
fn it_answers_reads_as_the_portal_backend_did() {
    let served = Served::start("reads");
    let proxy = served.proxy();
    served.rt.block_on(async {
        let everything: AllSettings = proxy.call("ReadAll", &(Vec::<&str>::new(),)).await.unwrap();
        assert_eq!(u32::try_from(&everything[APPEARANCE][KEY]).unwrap(), 0);
        let under: AllSettings = proxy
            .call("ReadAll", &(vec!["org.freedesktop.*"],))
            .await
            .unwrap();
        assert!(under.contains_key(APPEARANCE));
        let other: AllSettings = proxy
            .call("ReadAll", &(vec!["org.gnome.*"],))
            .await
            .unwrap();
        assert!(other.is_empty());
        let one: OwnedValue = proxy.call("Read", &(APPEARANCE, KEY)).await.unwrap();
        assert_eq!(u32::try_from(one).unwrap(), 0);
        let missing = proxy
            .call::<_, _, OwnedValue>("Read", &(APPEARANCE, "color-scheme"))
            .await
            .unwrap_err();
        let zbus::Error::MethodError(name, _, _) = missing else {
            panic!("{missing:?}");
        };
        assert_eq!(name.as_str(), "org.freedesktop.portal.Error.NotFound");
        let version: u32 = proxy.get_property("version").await.unwrap();
        assert_eq!(version, 1);
    });
}

#[test]
fn a_pulse_flips_reduced_motion_and_back_while_gtk_colours_exist() {
    let served = Served::start("pulse");
    let mut client = served.core.client(Role::Ctl);
    served.rt.block_on(async {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(IFACE)
            .unwrap()
            .member("SettingChanged")
            .unwrap()
            .build();
        let mut signals = zbus::MessageStream::for_match_rule(rule, &served.conn, None)
            .await
            .unwrap();
        client.call("portal.pulse", json!({})).unwrap().unwrap();
        let reduce = (APPEARANCE.to_string(), KEY.to_string(), 1);
        let back = (APPEARANCE.to_string(), KEY.to_string(), 0);
        assert_eq!(next_change(&mut signals).await, Some(reduce));
        assert_eq!(next_change(&mut signals).await, Some(back));
        fs::remove_file(served.config.join("mars/theme/gtk4.css")).unwrap();
        client.call("portal.pulse", json!({})).unwrap().unwrap();
        assert_eq!(
            next_change(&mut signals).await,
            None,
            "no GTK colours, no pulse"
        );
    });
}

#[test]
fn a_backend_still_running_keeps_the_name_until_it_leaves() {
    let bus = Bus::start(BusKind::Session);
    let config = config_dir("queued");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let before = rt.block_on(async {
        let conn = zbus::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .build()
            .await
            .unwrap();
        conn.request_name(NAME).await.unwrap();
        conn
    });
    let core = Core::start_with(
        &["--modules", "portal", "--allow", "portal"],
        &[
            ("DBUS_SESSION_BUS_ADDRESS", bus.address.as_str()),
            ("XDG_CONFIG_HOME", config.to_str().unwrap()),
        ],
    );
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "portal")["owned"] == false
    });
    rt.block_on(before.release_name(NAME)).unwrap();
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "portal")["owned"] == true
    });
    common::remove_dir_if_present(&config);
}
