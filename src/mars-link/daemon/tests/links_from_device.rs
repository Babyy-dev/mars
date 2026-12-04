#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]
#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the arguments a fake ignores"
)]

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use mars_link_proto::PairingCode;
use tokio::sync::mpsc;
use tokio::time;
use zbus::Connection;
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;

mod common;

use common::WAIT;
use common::announce_and_be_dialled;
use common::identity_dialled_by;
use common::link_proxy;
use common::pair;
use common::send_packet;
use common::wait_until_linked;

const SHARED_LINK: &str = "https://example.com/article?ref=phone#top";
const ASKED_LINK: &str = "https://example.com/asked?a=1&b=<2>";
const ASKED_LINK_SHOWN: &str = "https://example.com/asked?a=1&amp;b=&lt;2&gt;";
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const OPEN_ACTION: &str = "default";

struct FakeOpener {
    folder: PathBuf,
    opened: PathBuf,
}

impl FakeOpener {
    fn install(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let opened = folder.join("opened");
        std::fs::remove_file(&opened).ok();
        let script = folder.join("xdg-open");
        let body = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n",
            opened.display()
        );
        std::fs::write(&script, body).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { folder, opened }
    }

    fn path_with_it_first(&self) -> String {
        let system = std::env::var("PATH").unwrap_or_default();
        format!("{}:{system}", self.folder.display())
    }

    fn opened(&self) -> Vec<String> {
        std::fs::read_to_string(&self.opened)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for FakeOpener {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder).ok();
    }
}

struct NoticeServer {
    shown: mpsc::UnboundedSender<(u32, String)>,
    next_id: u32,
}

#[interface(name = "org.freedesktop.Notifications")]
impl NoticeServer {
    #[expect(
        clippy::too_many_arguments,
        reason = "the Notify call has eight arguments"
    )]
    fn notify(
        &mut self,
        _app: &str,
        _replaces: u32,
        _icon: &str,
        _summary: &str,
        body: &str,
        _actions: Vec<String>,
        _hints: HashMap<String, OwnedValue>,
        _timeout: i32,
    ) -> u32 {
        self.next_id += 1;
        self.shown.send((self.next_id, body.to_owned())).unwrap();
        self.next_id
    }

    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, key: &str) -> zbus::Result<()>;
}

struct FakeNotices {
    connection: Connection,
    shown: mpsc::UnboundedReceiver<(u32, String)>,
}

impl FakeNotices {
    async fn serve(address: &str) -> Self {
        let (sender, shown) = mpsc::unbounded_channel();
        let server = NoticeServer {
            shown: sender,
            next_id: 0,
        };
        let connection = zbus::connection::Builder::address(address)
            .unwrap()
            .name(NOTIFICATIONS)
            .unwrap()
            .serve_at(NOTIFICATIONS_PATH, server)
            .unwrap()
            .build()
            .await
            .unwrap();
        Self { connection, shown }
    }

    async fn next_shown(&mut self) -> (u32, String) {
        self.shown.recv().await.unwrap()
    }

    async fn press_open(&self, id: u32) {
        let emitter = SignalEmitter::new(&self.connection, NOTIFICATIONS_PATH).unwrap();
        NoticeServer::action_invoked(&emitter, id, OPEN_ACTION)
            .await
            .unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_link_shared_on_the_device_opens_on_the_laptop_unless_turned_off_and_bad_ones_never() {
    let name = format!("mars-link-links-from-device-test-{}", std::process::id());
    let opener = FakeOpener::install(&format!("{name}-bin"));
    let (_running, address) = common::spawn(&name, |daemon, state| {
        daemon
            .arg("--state")
            .arg(state)
            .env("PATH", opener.path_with_it_first());
    });
    let proxy = link_proxy(&address).await;
    let code: String = proxy.call("StartPairing", &()).await.unwrap();
    let laptop = code.parse::<PairingCode>().unwrap().laptop;
    let _: () = proxy.call("CancelPairing", &()).await.unwrap();
    let device = identity_dialled_by(&laptop);
    let (code, paired) = pair(&proxy, &device).await;
    let (mut stream, _records, mut session) =
        announce_and_be_dialled(&device, &code, &paired).await;
    wait_until_linked(&proxy).await;

    for refused in ["file:///etc/passwd", "javascript:alert(1)", "https://"] {
        let body = serde_json::json!({ "url": refused });
        send_packet(&mut stream, &mut session.sealer, "mars.url.open", body).await;
    }
    let body = serde_json::json!({ "url": SHARED_LINK });
    send_packet(&mut stream, &mut session.sealer, "mars.url.open", body).await;

    time::timeout(WAIT, async {
        while opener.opened().is_empty() {
            time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    time::sleep(Duration::from_millis(200)).await;
    assert_eq!(opener.opened(), [SHARED_LINK]);

    let mut notices = FakeNotices::serve(&address).await;
    let key = device.public().to_string();
    let set: bool = proxy.call("SetOpensLinks", &(&key, false)).await.unwrap();
    assert!(set);
    let devices: Vec<(String, String, String, String, bool)> =
        proxy.call("Devices", &()).await.unwrap();
    assert!(!devices[0].4);
    let body = serde_json::json!({ "url": ASKED_LINK });
    send_packet(&mut stream, &mut session.sealer, "mars.url.open", body).await;
    let (id, shown) = time::timeout(WAIT, notices.next_shown()).await.unwrap();
    assert_eq!(shown, ASKED_LINK_SHOWN, "the link shows as the text it is");
    assert_eq!(
        opener.opened(),
        [SHARED_LINK],
        "with links turned off for the device, nothing opens before Open"
    );

    notices.press_open(id).await;
    time::timeout(WAIT, async {
        while opener.opened().len() < 2 {
            time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(opener.opened(), [SHARED_LINK, ASKED_LINK]);
}
