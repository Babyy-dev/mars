use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Map, Value, json};
use thiserror::Error;

use super::store::{PUBLIC_FILE_MODE, replace_file};

pub(super) const FILE_NAME: &str = "settings.json";

#[derive(Debug, Error)]
pub(super) enum SettingError {
    #[error("{0} isn't a setting")]
    Unknown(String),
    #[error("{0} has another kind of value")]
    WrongKind(String),
    #[error("settings.json: {0}")]
    Write(#[from] io::Error),
}

fn defaults() -> Map<String, Value> {
    [
        ("live", json!(true)),
        ("hands_free", json!(true)),
        ("cleanup", json!(true)),
        ("learn", json!(true)),
        ("pill", json!(true)),
        ("history", json!(true)),
        ("unload_after", json!(30)),
        ("lower", json!("speakers")),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value))
    .collect()
}

fn as_kind_of(default: &Value, value: &Value) -> Option<Value> {
    match (default, value) {
        (Value::Bool(_), Value::Bool(_)) | (Value::String(_), Value::String(_)) => {
            Some(value.clone())
        }
        (Value::Number(_), Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().filter(|f| f.fract() == 0.0).map(whole))
            .map(Value::from),
        _ => None,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a whole number of minutes, checked to have no fraction"
)]
fn whole(number: f64) -> i64 {
    number as i64
}

fn file_object(dir: &Path) -> Map<String, Value> {
    fs::read(dir.join(FILE_NAME))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| match value {
            Value::Object(object) => Some(object),
            _ => None,
        })
        .unwrap_or_default()
}

fn effective(dir: &Path) -> Map<String, Value> {
    let from_file = file_object(dir);
    let mut values = defaults();
    for (key, default) in defaults() {
        if let Some(value) = from_file.get(&key).and_then(|v| as_kind_of(&default, v)) {
            values.insert(key, value);
        }
    }
    values
}

pub(super) fn values(dir: &Path) -> Value {
    Value::Object(effective(dir))
}

pub(super) fn set(dir: &Path, key: &str, value: &Value) -> Result<(), SettingError> {
    let default = defaults()
        .remove(key)
        .ok_or_else(|| SettingError::Unknown(key.to_string()))?;
    let value = as_kind_of(&default, value).ok_or_else(|| SettingError::WrongKind(key.into()))?;
    let mut written = effective(dir);
    for (other, kept) in file_object(dir) {
        written.entry(other).or_insert(kept);
    }
    written.insert(key.to_string(), value);
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(&written).expect("a JSON map always serializes")
    );
    replace_file(&dir.join(FILE_NAME), &text, PUBLIC_FILE_MODE)?;
    Ok(())
}
