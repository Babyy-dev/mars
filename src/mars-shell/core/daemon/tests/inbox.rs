#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]
#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the fake's arguments it ignores"
)]

pub mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use common::{Bus, BusKind, Core, LONG_WAIT, eventually, snap};
use mars_core_proto::Role;
use serde_json::json;
use zbus::zvariant::OwnedValue;

type Log = Arc<Mutex<Vec<String>>>;

struct Fake {
    log: Log,
    state: String,
    unread: u32,
    call: HashMap<String, OwnedValue>,
}

#[expect(clippy::unused_self, reason = "zbus's interface methods take &self")]
#[zbus::interface(name = "org.mars.Inbox1")]
impl Fake {
    fn send_text(&self, _chat: &str, _text: &str, _reply_to: &str, _preview: bool) -> String {
        self.log.lock().unwrap().push("SendText".into());
        String::new()
    }
    fn mark_read(&self, _chat: &str) {
        self.log.lock().unwrap().push("MarkRead".into());
    }
    fn viewing(&self, _chat: &str) {
        self.log.lock().unwrap().push("Viewing".into());
    }
    fn list_chats(&self, _limit: u32, _search: &str) -> Vec<(String, String)> {
        self.log.lock().unwrap().push("ListChats".into());
        Vec::new()
    }
    fn logout(&self) {
        self.log.lock().unwrap().push("Logout".into());
    }
    #[zbus(property)]
    fn state(&self) -> String {
        self.state.clone()
    }
    #[zbus(property)]
    fn unread(&self) -> u32 {
        self.unread
    }
    #[zbus(property)]
    fn pairing_code(&self) -> String {
        String::new()
    }
    #[zbus(property)]
    fn account(&self) -> String {
        "someone.example".into()
    }
    #[zbus(property)]
    fn call(&self) -> HashMap<String, OwnedValue> {
        self.call
            .iter()
            .map(|(k, v)| (k.clone(), v.try_clone().unwrap()))
            .collect()
    }
}

async fn serve(address: &str, name: &str, log: Log, state: &str, unread: u32) -> zbus::Connection {
    let fake = Fake {
        log,
        state: state.into(),
        unread,
        call: HashMap::new(),
    };
    zbus::connection::Builder::address(address)
        .unwrap()
        .name(name.to_string())
        .unwrap()
        .serve_at("/org/mars/Inbox", fake)
        .unwrap()
        .build()
        .await
        .unwrap()
}

#[test]
fn services_and_the_bar_icon_read_only() {
    let bus = Bus::start(BusKind::Session);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let log: Log = Arc::default();
    let chat = rt.block_on(serve(
        &bus.address,
        "org.mars.Inbox.Chat",
        Arc::clone(&log),
        "connected",
        2,
    ));
    let core = Core::start_with(
        &["--modules", "inbox", "--observe"],
        &[("DBUS_SESSION_BUS_ADDRESS", bus.address.as_str())],
    );

    eventually(LONG_WAIT, || {
        snap(&core.socket(), "inbox.bar")["unread"] == 2
    });
    let rows = snap(&core.socket(), "inbox.services");
    assert_eq!(rows[0]["id"], "Chat");
    assert_eq!(
        (rows[0]["state"].clone(), rows[0]["account"].clone()),
        (json!("connected"), json!("someone.example"))
    );
    assert_eq!(
        snap(&core.socket(), "inbox.bar")["tooltip"],
        "Chat: 2 unread"
    );
    assert_eq!(snap(&core.socket(), "inbox.call"), json!({"on": false}));

    call_rings_and_unread_clears(&rt, &chat);
    eventually(LONG_WAIT, || {
        snap(&core.socket(), "inbox.bar")["state"] == "quiet"
    });
    eventually(LONG_WAIT, || {
        snap(&core.socket(), "inbox.call")["service"] == "Chat"
    });
    assert_eq!(snap(&core.socket(), "inbox.call")["name"], "A Person");

    let demo = rt.block_on(serve(
        &bus.address,
        "org.mars.Inbox.Demo",
        Arc::clone(&log),
        "pairing",
        0,
    ));
    a_second_daemon_comes_and_the_first_goes(&core, chat);
    every_acting_command_is_denied(&core);
    drop(core);
    drop(demo);
    let called = log.lock().unwrap().clone();
    assert!(
        called.iter().all(|m| m == "ListChats"),
        "core called {called:?}"
    );
}

fn call_rings_and_unread_clears(rt: &tokio::runtime::Runtime, chat: &zbus::Connection) {
    rt.block_on(async {
        let iface = chat
            .object_server()
            .interface::<_, Fake>("/org/mars/Inbox")
            .await
            .unwrap();
        let mut f = iface.get_mut().await;
        f.unread = 0;
        f.unread_changed(iface.signal_emitter()).await.unwrap();
        f.call.insert(
            "id".into(),
            OwnedValue::try_from(zbus::zvariant::Value::from("c1")).unwrap(),
        );
        f.call.insert(
            "name".into(),
            OwnedValue::try_from(zbus::zvariant::Value::from("A Person")).unwrap(),
        );
        f.call_changed(iface.signal_emitter()).await.unwrap();
    });
}

fn a_second_daemon_comes_and_the_first_goes(core: &Core, chat: zbus::Connection) {
    eventually(LONG_WAIT, || {
        snap(&core.socket(), "inbox.services")
            .as_array()
            .is_some_and(|a| a.len() == 2)
    });
    eventually(LONG_WAIT, || {
        snap(&core.socket(), "inbox.bar")["tooltip"]
            == "Chat: nothing unread\nDemo: waiting to be linked"
    });
    drop(chat);
    eventually(LONG_WAIT, || {
        snap(&core.socket(), "inbox.services")
            .as_array()
            .is_some_and(|a| a.len() == 1)
    });
    assert_eq!(snap(&core.socket(), "inbox.bar")["state"], "away");
}

fn every_acting_command_is_denied(core: &Core) {
    let mut ui = core.client(Role::Ui);
    for verb in [
        "inbox.send",
        "inbox.read",
        "inbox.viewing",
        "inbox.call_method",
    ] {
        assert_eq!(
            ui.call(verb, json!({"service": "Demo"}))
                .unwrap()
                .unwrap_err()
                .code,
            "denied",
            "{verb}"
        );
    }
}
