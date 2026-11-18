use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::Reader;
use super::chat_lists::Spec;
use super::chats;
use super::commands::arg;
use crate::mailbox::{Cmd, CmdError};
use crate::options;

const SAVED_KEY: &str = "hidden_in_all";

fn saved_file() -> PathBuf {
    options::user_dir("XDG_STATE_HOME")
        .filter(|dir| !dir.is_empty())
        .map_or_else(
            || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/state"),
            PathBuf::from,
        )
        .join("mars/inbox.json")
}

pub(super) fn load() -> BTreeSet<String> {
    let Ok(text) = fs::read_to_string(saved_file()) else {
        return BTreeSet::new();
    };
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|saved| saved.get(SAVED_KEY).and_then(Value::as_array).cloned())
        .map(|names| {
            names
                .iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

async fn save(file: &Path, hidden: BTreeSet<String>) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    let written = file.with_extension("tmp");
    tokio::fs::write(&written, json!({ SAVED_KEY: hidden }).to_string()).await?;
    tokio::fs::rename(&written, file).await
}

impl Reader {
    pub(super) fn show_in_all(&mut self, cmd: Cmd) {
        let service = arg(&cmd, "service");
        let Some(shown) = cmd.args.get("shown").and_then(Value::as_bool) else {
            return cmd
                .reply
                .err(CmdError::bad_request("shown: true or false".into()));
        };
        let changed = if shown {
            self.hidden_in_all.remove(&service)
        } else {
            self.hidden_in_all.insert(service)
        };
        cmd.reply.ok(json!({}));
        if !changed {
            return;
        }
        self.remember_hidden_in_all();
        self.publish_services();
        for topic in self.all_view_topics() {
            self.load(&topic);
        }
    }

    fn remember_hidden_in_all(&self) {
        if self.ctx.acting().is_err() {
            return;
        }
        let hidden = self.hidden_in_all.clone();
        self.ctx.spawn(async move {
            if let Err(error) = save(&saved_file(), hidden).await {
                log::warn!("inbox: remembering the accounts hidden from All: {error}");
            }
        });
    }

    fn all_view_topics(&self) -> Vec<String> {
        self.views
            .iter()
            .filter(|(_, chats_view)| {
                matches!(&chats_view.spec, Spec::Window { view, .. } if view == chats::ALL)
            })
            .map(|(topic, _)| topic.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::chats::{ALL, YOU, view_includes};

    #[test]
    fn a_hidden_account_leaves_all_and_nothing_else() {
        let hidden = BTreeSet::from(["Gmail".to_string()]);
        assert!(!view_includes(ALL, "Gmail", &hidden));
        assert!(view_includes(ALL, "WhatsApp", &hidden));
        assert!(view_includes(YOU, "Gmail", &hidden));
        assert!(view_includes("Gmail", "Gmail", &hidden));
    }
}
