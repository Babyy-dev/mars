use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use thiserror::Error;
use zbus::zvariant::{OwnedValue, Value as BusValue};
use zbus::{Connection, MatchRule, MessageStream};

use super::random_hex;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";
const GLOB_PATTERN: u32 = 0;
const CHOSEN: u32 = 0;
const FILE_SCHEME: &str = "file://";

#[derive(Debug, Error)]
pub(crate) enum ChooserError {
    #[error("{0}")]
    Bus(#[from] zbus::Error),
    #[error("{0}")]
    Body(#[from] zbus::zvariant::Error),
    #[error("the file chooser went away without answering")]
    NoAnswer,
}

pub(crate) struct Ask<'a> {
    pub title: &'a str,
    pub filter_name: &'a str,
    pub globs: &'a [&'a str],
    pub multiple: bool,
    pub folder: Option<&'a Path>,
}

fn path_of(uri: &str) -> Option<PathBuf> {
    let encoded = uri.strip_prefix(FILE_SCHEME)?;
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
    Some(PathBuf::from(OsString::from_vec(decoded)))
}

fn with_nul(folder: &Path) -> Vec<u8> {
    let mut bytes = folder.as_os_str().as_bytes().to_vec();
    bytes.push(0);
    bytes
}

pub(crate) async fn files_chosen(
    conn: &Connection,
    ask: &Ask<'_>,
) -> Result<Vec<PathBuf>, ChooserError> {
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
    let patterns: Vec<(u32, &str)> = ask.globs.iter().map(|g| (GLOB_PATTERN, *g)).collect();
    let filter = (ask.filter_name, patterns);
    let folder = ask.folder.map(with_nul);
    let mut options: HashMap<&str, BusValue<'_>> = HashMap::new();
    options.insert("handle_token", token.as_str().into());
    options.insert("multiple", ask.multiple.into());
    options.insert("filters", vec![filter.clone()].into());
    options.insert("current_filter", filter.into());
    if let Some(folder) = &folder {
        options.insert("current_folder", folder.as_slice().into());
    }
    conn.call_method(
        Some(PORTAL),
        PORTAL_PATH,
        Some(CHOOSER),
        "OpenFile",
        &("", ask.title, options),
    )
    .await?;
    let answer = responses.next().await.ok_or(ChooserError::NoAnswer)??;
    let (response, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    if response != CHOSEN {
        return Ok(Vec::new());
    }
    let uris: Vec<String> = results
        .get("uris")
        .and_then(|uris| Vec::<String>::try_from(uris.try_clone().ok()?).ok())
        .unwrap_or_default();
    Ok(uris.iter().filter_map(|uri| path_of(uri)).collect())
}
