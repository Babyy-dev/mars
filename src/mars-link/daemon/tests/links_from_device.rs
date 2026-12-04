#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use mars_link_proto::PairingCode;
use tokio::time;

mod common;

use common::WAIT;
use common::announce_and_be_dialled;
use common::identity_dialled_by;
use common::link_proxy;
use common::pair;
use common::send_packet;
use common::wait_until_linked;

const SHARED_LINK: &str = "https://example.com/article?ref=phone#top";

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

#[tokio::test(flavor = "current_thread")]
async fn a_link_shared_on_the_device_opens_on_the_laptop_and_bad_ones_do_not() {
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
}
