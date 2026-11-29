use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::module::Ctx;
use crate::util::xdg;

use super::BADGE;

pub(super) const FILE: &str = "updates.json";

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Badge {
    count: u64,
    bytes: u64,
    restart: bool,
    blocking_news: bool,
}

#[must_use]
pub(super) fn folder() -> PathBuf {
    xdg::state().join("mars/store")
}

pub(super) async fn publish(ctx: &Ctx, updates: &Path) {
    let badge = match tokio::fs::read(updates).await {
        Ok(text) => serde_json::from_slice(&text).unwrap_or_else(|error| {
            log::info!("{}: {error}", updates.display());
            Badge::default()
        }),
        Err(error) => {
            if error.kind() != ErrorKind::NotFound {
                log::info!("{}: {error}", updates.display());
            }
            Badge::default()
        }
    };
    ctx.state(BADGE, json!(badge));
}
