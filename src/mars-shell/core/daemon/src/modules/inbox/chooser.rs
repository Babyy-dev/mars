use std::collections::HashMap;

use futures_util::StreamExt;
use serde_json::json;
use thiserror::Error;
use zbus::zvariant::{OwnedValue, Value as ZValue};
use zbus::{Connection, MatchRule, MessageStream};

use super::Reader;
use super::commands::arg;
use crate::mailbox::{Cmd, CmdError};
use crate::util::random_hex;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";
const ATTACH_TITLE: &str = "Send a photo or a file";
const STATUS_TITLE: &str = "A photo or a video for your Status";
const STATUS_FILTER: &str = "Photos and videos";
const STATUS_MEDIA: [&str; 3] = ["image/jpeg", "image/png", "video/mp4"];
const MIME_PATTERN: u32 = 1;
const CHOSEN: u32 = 0;
const FILE_SCHEME: &str = "file://";

#[derive(Debug, Error)]
enum ChooserError {
    #[error("{0}")]
    Bus(#[from] zbus::Error),
    #[error("{0}")]
    Body(#[from] zbus::zvariant::Error),
    #[error("the file chooser went away without answering")]
    NoAnswer,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Attach,
    Status,
}

fn from_uri(uri: &str) -> String {
    let Some(encoded) = uri.strip_prefix(FILE_SCHEME) else {
        return String::new();
    };
    let bytes = encoded.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| encoded.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(byte) = escaped {
            decoded.push(byte);
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

async fn chosen(conn: &Connection, purpose: Purpose) -> Result<String, ChooserError> {
    let sender = conn
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default();
    let token = format!("mars_core_{}", random_hex());
    let request = format!("{PORTAL_PATH}/request/{sender}/{token}");
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(REQUEST)?
        .member("Response")?
        .path(request.as_str())?
        .build();
    let mut responses = MessageStream::for_match_rule(rule, conn, None).await?;
    let mut options: HashMap<&str, ZValue<'_>> = HashMap::new();
    options.insert("handle_token", token.as_str().into());
    let title = match purpose {
        Purpose::Attach => ATTACH_TITLE,
        Purpose::Status => {
            let patterns: Vec<(u32, &str)> =
                STATUS_MEDIA.iter().map(|m| (MIME_PATTERN, *m)).collect();
            options.insert("filters", vec![(STATUS_FILTER, patterns)].into());
            STATUS_TITLE
        }
    };
    conn.call_method(
        Some(PORTAL),
        PORTAL_PATH,
        Some(CHOOSER),
        "OpenFile",
        &("", title, options),
    )
    .await?;
    let answer = responses.next().await.ok_or(ChooserError::NoAnswer)??;
    let (response, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    if response != CHOSEN {
        return Ok(String::new());
    }
    let uris: Vec<String> = results
        .get("uris")
        .and_then(|uris| Vec::<String>::try_from(uris.try_clone().ok()?).ok())
        .unwrap_or_default();
    Ok(uris.first().map(|uri| from_uri(uri)).unwrap_or_default())
}

impl Reader {
    pub(super) fn choose_file(&self, cmd: Cmd) {
        let purpose = if arg(&cmd, "purpose") == "status" {
            Purpose::Status
        } else {
            Purpose::Attach
        };
        let conn = self.conn.clone();
        self.ctx.spawn(async move {
            match chosen(&conn, purpose).await {
                Ok(path) => cmd.reply.ok(json!({"path": path})),
                Err(why) => cmd.reply.err(CmdError::new("failed", why.to_string())),
            }
        });
    }
}
