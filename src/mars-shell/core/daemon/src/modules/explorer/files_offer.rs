use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::time::Instant;

use super::super::fileops::CLIPBOARD_TYPES;
use super::super::fileops::mounts::{FILE_SYSTEM_LIMIT, stallable_top};
use crate::mailbox::CmdError;

const MARK_LENGTH: usize = 64;

pub(super) type Types = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct FilesOffer {
    pub types: Types,
    #[serde(default)]
    pub image: String,
    pub mark: String,
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
struct Leaving {
    offer: Option<FilesOffer>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub(super) struct Pasting {
    pub job: String,
    pub types: Types,
}

pub(super) fn leaving(args: &Value) -> Result<Option<FilesOffer>, CmdError> {
    let leaving: Leaving = serde_json::from_value(args.clone())
        .map_err(|error| CmdError::bad_request(format!("explorer.leaving: {error}")))?;
    if let Some(offer) = &leaving.offer {
        known_types("offer.types", &offer.types)?;
        if !offer.image.is_empty() && !Path::new(&offer.image).is_absolute() {
            return Err(CmdError::bad_request(
                "offer.image: an absolute path or empty".into(),
            ));
        }
        if !is_mark(&offer.mark) {
            return Err(CmdError::bad_request(format!(
                "offer.mark: 1-{MARK_LENGTH} letters, digits or dashes"
            )));
        }
    }
    Ok(leaving.offer)
}

pub(super) fn pasting(args: &Value) -> Result<Pasting, CmdError> {
    let pasting: Pasting = serde_json::from_value(args.clone())
        .map_err(|error| CmdError::bad_request(format!("explorer.pasting: {error}")))?;
    known_types("types", &pasting.types)?;
    Ok(pasting)
}

fn is_mark(mark: &str) -> bool {
    (1..=MARK_LENGTH).contains(&mark.len())
        && mark
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-')
}

fn known_types(field: &str, types: &Types) -> Result<(), CmdError> {
    if types.is_empty() {
        return Err(CmdError::bad_request(format!("{field}: at least one type")));
    }
    match types
        .keys()
        .find(|name| !CLIPBOARD_TYPES.contains(&name.as_str()))
    {
        Some(name) => Err(CmdError::bad_request(format!(
            "{field}: {name} is not a files clipboard type"
        ))),
        None => Ok(()),
    }
}

#[derive(Clone, Default)]
pub(super) struct HandOvers {
    started: Arc<AtomicU64>,
    sent: Arc<Mutex<u64>>,
    checking_picture: Arc<tokio::sync::Mutex<()>>,
}

impl HandOvers {
    pub(super) fn next_turn(&self) -> u64 {
        self.started.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(super) fn send_unless_overtaken(&self, turn: u64, send: impl FnOnce()) -> bool {
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        if turn <= *sent {
            return false;
        }
        *sent = turn;
        send();
        true
    }

    pub(super) async fn with_safe_picture(&self, mut offer: FilesOffer) -> FilesOffer {
        if offer.image.is_empty() {
            return offer;
        }
        if let Err(reason) = self.check_picture(PathBuf::from(&offer.image)).await {
            log::warn!(
                "explorer: {} offered without its picture: {reason}",
                offer.image
            );
            offer.image.clear();
        }
        offer
    }

    async fn check_picture(&self, picture: PathBuf) -> Result<(), &'static str> {
        if stallable_top(&picture).is_some() {
            return Err("it is on a mount that may stall");
        }
        let deadline = Instant::now() + FILE_SYSTEM_LIMIT;
        let turn =
            tokio::time::timeout_at(deadline, Arc::clone(&self.checking_picture).lock_owned())
                .await
                .map_err(|_| "an earlier picture check is still stuck")?;
        let looked = tokio::task::spawn_blocking(move || {
            let regular = picture.metadata().is_ok_and(|meta| meta.is_file());
            drop(turn);
            regular
        });
        match tokio::time::timeout_at(deadline, looked).await {
            Ok(Ok(true)) => Ok(()),
            Ok(_) => Err("it is not a regular file"),
            Err(_) => Err("its disk did not answer in time"),
        }
    }
}

pub(super) fn used_up_cuts(pasting: &mut BTreeMap<String, Types>, jobs: &Value) -> Vec<Types> {
    let rows = jobs.as_array().map(Vec::as_slice).unwrap_or_default();
    let mut used_up = Vec::new();
    pasting.retain(|job, types| {
        let Some(row) = rows.iter().find(|row| row["id"] == job.as_str()) else {
            return false;
        };
        if row["ended"].is_null() {
            return true;
        }
        if moved_without_problems(row) {
            used_up.push(types.clone());
        }
        false
    });
    used_up
}

fn moved_without_problems(row: &Value) -> bool {
    row["phase"] == "done" && row["problems"].as_array().is_some_and(Vec::is_empty)
}
