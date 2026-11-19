use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;

use serde_json::{Map, Value, json};
use tokio::sync::watch;

use super::Reader;
use super::pauses::Ours;
use crate::module::Ctx;
use crate::options;

const HIDDEN_IN_ALL: &str = "hidden_in_all";
const PAUSE_WITH_DND: &str = "pause_with_dnd";
const PAUSED_FOR_DND: &str = "paused_for_dnd";
const ORDER: &str = "order";

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Saved {
    pub hidden_in_all: BTreeSet<String>,
    pub pause_with_dnd: BTreeMap<String, bool>,
    pub paused_for_dnd: BTreeMap<String, Ours>,
    pub order: Vec<String>,
}

fn saved_file() -> PathBuf {
    options::user_dir("XDG_STATE_HOME")
        .filter(|dir| !dir.is_empty())
        .map_or_else(
            || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/state"),
            PathBuf::from,
        )
        .join("mars/inbox.json")
}

fn object<'a>(saved: &'a Value, key: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    saved
        .get(key)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
}

fn names<'a>(saved: &'a Value, key: &str) -> impl Iterator<Item = String> + 'a {
    saved
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(String::from)
}

fn parsed(saved: &Value) -> Saved {
    Saved {
        hidden_in_all: names(saved, HIDDEN_IN_ALL).collect(),
        pause_with_dnd: object(saved, PAUSE_WITH_DND)
            .filter_map(|(service, pause)| Some((service.clone(), pause.as_bool()?)))
            .collect(),
        paused_for_dnd: object(saved, PAUSED_FOR_DND)
            .filter_map(|(service, ours)| Some((service.clone(), ours_of(ours)?)))
            .collect(),
        order: names(saved, ORDER).collect(),
    }
}

fn ours_of(saved: &Value) -> Option<Ours> {
    Some(Ours {
        until: saved.get("until")?.as_i64()?,
        seen: saved.get("seen")?.as_bool()?,
        given_up: saved.get("given_up")?.as_bool()?,
    })
}

pub(super) fn load() -> Saved {
    fs::read_to_string(saved_file())
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|saved| parsed(&saved))
        .unwrap_or_default()
}

fn written(saved: &Saved) -> Value {
    let pauses: Map<String, Value> = saved
        .pause_with_dnd
        .iter()
        .map(|(service, pause)| (service.clone(), (*pause).into()))
        .collect();
    let paused: Map<String, Value> = saved
        .paused_for_dnd
        .iter()
        .map(|(service, ours)| {
            let ours = json!({"until": ours.until, "seen": ours.seen, "given_up": ours.given_up});
            (service.clone(), ours)
        })
        .collect();
    json!({HIDDEN_IN_ALL: saved.hidden_in_all, PAUSE_WITH_DND: pauses, PAUSED_FOR_DND: paused,
           ORDER: saved.order})
}

async fn save(file: &Path, saved: &Saved, serial: u64) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    let temporary = file.with_extension(format!("{}.{serial}.tmp", process::id()));
    tokio::fs::write(&temporary, written(saved).to_string()).await?;
    tokio::fs::rename(&temporary, file).await
}

pub(super) struct Writer {
    latest: watch::Sender<Option<Saved>>,
}

impl Writer {
    pub(super) fn start(ctx: &Ctx) -> Writer {
        let (latest, mut changes) = watch::channel(None::<Saved>);
        ctx.spawn(async move {
            let file = saved_file();
            let mut serial = 0;
            while changes.changed().await.is_ok() {
                let Some(saved) = changes.borrow_and_update().clone() else {
                    continue;
                };
                serial += 1;
                if let Err(error) = save(&file, &saved, serial).await {
                    log::warn!("inbox: remembering {}: {error}", file.display());
                }
            }
        });
        Writer { latest }
    }
}

impl Reader {
    pub(super) fn remember(&self) {
        if self.ctx.acting().is_err() {
            return;
        }
        self.writer.latest.send_replace(Some(Saved {
            hidden_in_all: self.hidden_in_all.clone(),
            pause_with_dnd: self.pauses.remembered.clone(),
            paused_for_dnd: self.pauses.ours.clone(),
            order: self.order.clone(),
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back_the_same() {
        let saved = Saved {
            hidden_in_all: BTreeSet::from(["Gmail".to_string()]),
            pause_with_dnd: BTreeMap::from([("Slack".into(), true), ("Slack2".into(), false)]),
            paused_for_dnd: BTreeMap::from([(
                "Slack".into(),
                Ours {
                    until: 1_800_000_000,
                    seen: true,
                    given_up: false,
                },
            )]),
            order: vec!["Slack".into(), "WhatsApp".into()],
        };
        assert_eq!(parsed(&written(&saved)), saved);
        let before_pauses = json!({"hidden_in_all": ["Telegram"]});
        assert_eq!(
            parsed(&before_pauses).hidden_in_all,
            BTreeSet::from(["Telegram".to_string()])
        );
        assert!(parsed(&before_pauses).order.is_empty());
    }
}
