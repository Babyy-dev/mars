use std::path::PathBuf;

use serde_json::{Value, json};
use tokio::fs;

use super::translate;
use crate::util::xdg;

const FIRST_LANGUAGE: &str = "en";

fn saved_file() -> PathBuf {
    xdg::user_state().join("mars/lens.json")
}

#[must_use]
pub(super) fn known(code: &str) -> bool {
    translate::LANGUAGES.iter().any(|(known, _)| *known == code)
}

pub(super) async fn saved() -> String {
    let saved: Option<Value> = fs::read(saved_file())
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    saved
        .as_ref()
        .and_then(|saved| saved.get("language"))
        .and_then(Value::as_str)
        .filter(|code| known(code))
        .unwrap_or(FIRST_LANGUAGE)
        .to_string()
}

pub(super) async fn save(code: &str) -> std::io::Result<()> {
    let file = saved_file();
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).await?;
    }
    fs::write(file, json!({ "language": code }).to_string()).await
}
