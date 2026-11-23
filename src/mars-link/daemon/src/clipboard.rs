use std::io;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use mars_link_core::DeviceView;
use mars_link_core::NodeHandle;
use mars_link_core::lock;
use mars_link_proto::PublicKey;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::process::Command;
use tokio::time;

use crate::packet::CLIPBOARD;
use crate::packet::CLIPBOARD_CONNECT;
use crate::packet::Packet;

const LONGEST_TEXT: usize = 1 << 20;
const WATCHER_RESTART: Duration = Duration::from_secs(5);
const UNKNOWN_TIME: u64 = 0;
const TEXT_TYPE: &str = "text/plain;charset=utf-8";
const PRINT_UNLESS_SECRET: &str =
    "wl-paste --list-types | grep -qx x-kde-passwordManagerHint || base64 -w0; echo";

#[derive(Clone)]
pub(crate) struct Clipboard {
    node: NodeHandle,
    known: Arc<Mutex<Known>>,
}

#[derive(Default)]
struct Known {
    text: String,
    changed_at_ms: u64,
}

impl Clipboard {
    pub(crate) fn new(node: NodeHandle) -> Self {
        Self {
            node,
            known: Arc::default(),
        }
    }

    pub(crate) async fn watch(self) {
        loop {
            if let Err(error) = self.follow_watcher().await {
                log::warn!("the clipboard watcher: {error}");
            }
            time::sleep(WATCHER_RESTART).await;
        }
    }

    pub(crate) fn on_packet(&self, packet: &Packet) {
        let Some(content) = packet.body.get("content").and_then(Value::as_str) else {
            return;
        };
        let sent_at_ms = packet
            .body
            .get("timestamp")
            .and_then(Value::as_u64)
            .unwrap_or(UNKNOWN_TIME);
        {
            let mut known = lock(&self.known);
            let newer = packet.kind == CLIPBOARD
                || (sent_at_ms != UNKNOWN_TIME && sent_at_ms > known.changed_at_ms);
            if !newer || known.text == content {
                return;
            }
            content.clone_into(&mut known.text);
            known.changed_at_ms = now_ms();
        }
        tokio::spawn(set_laptop_clipboard(content.to_owned()));
    }

    pub(crate) async fn on_linked(&self, device: PublicKey) {
        let packet = {
            let known = lock(&self.known);
            if known.changed_at_ms == UNKNOWN_TIME {
                return;
            }
            Packet::new(
                CLIPBOARD_CONNECT,
                json!({ "content": known.text, "timestamp": known.changed_at_ms }),
            )
        };
        self.node.send(device, packet.to_bytes()).await.ok();
    }

    async fn follow_watcher(&self) -> io::Result<()> {
        let mut watcher = Command::new("wl-paste")
            .args(["--type", "text", "--watch", "sh", "-c", PRINT_UNLESS_SECRET])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let output = watcher.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut lines = BufReader::new(output).lines();
        let mut starting_point = true;
        while let Some(line) = lines.next_line().await? {
            let copied = text_from(&line);
            if starting_point {
                starting_point = false;
                if let Some(text) = copied {
                    self.remember(text, UNKNOWN_TIME);
                }
                continue;
            }
            if let Some(text) = copied
                && self.remember(text.clone(), now_ms())
            {
                self.share(&text).await;
            }
        }
        Ok(())
    }

    fn remember(&self, text: String, changed_at_ms: u64) -> bool {
        let mut known = lock(&self.known);
        if known.text == text {
            return false;
        }
        known.text = text;
        known.changed_at_ms = changed_at_ms;
        true
    }

    async fn share(&self, text: &str) {
        let Ok(devices) = self.node.devices().await else {
            return;
        };
        let packet = Packet::new(CLIPBOARD, json!({ "content": text })).to_bytes();
        for device in devices.into_iter().filter(DeviceView::is_linked) {
            if let Ok(key) = device.key.parse() {
                self.node.send(key, packet.clone()).await.ok();
            }
        }
    }
}

pub(crate) fn text_packet(text: &str) -> Result<Vec<u8>, String> {
    if text.is_empty() {
        return Err("there is no text to send".to_owned());
    }
    if text.len() > LONGEST_TEXT {
        return Err("text over 1 MiB stays on the laptop".to_owned());
    }
    Ok(Packet::new(CLIPBOARD, json!({ "content": text, "announce": true })).to_bytes())
}

fn text_from(line: &str) -> Option<String> {
    let bytes = STANDARD.decode(line.trim()).ok()?;
    if bytes.is_empty() {
        return None;
    }
    if bytes.len() > LONGEST_TEXT {
        log::debug!("a copied text of {} bytes stays on the laptop", bytes.len());
        return None;
    }
    String::from_utf8(bytes).ok()
}

async fn set_laptop_clipboard(text: String) {
    let copied = async {
        let mut copier = Command::new("wl-copy")
            .args(["--type", TEXT_TYPE])
            .stdin(Stdio::piped())
            .spawn()?;
        let mut input = copier.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        input.write_all(text.as_bytes()).await?;
        drop(input);
        copier.wait().await
    };
    match copied.await {
        Ok(status) if status.success() => {}
        Ok(status) => log::warn!("wl-copy failed: {status}"),
        Err(error) => log::warn!("wl-copy: {error}"),
    }
}

fn now_ms() -> u64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since_epoch.as_millis()).unwrap_or(u64::MAX)
}
