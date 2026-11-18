use serde_json::{Value, json};

use super::Reader;
use super::chat_lists::Spec;
use super::chats;
use super::commands::arg;
use crate::mailbox::{Cmd, CmdError};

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
        self.remember();
        self.publish_services();
        for topic in self.all_view_topics() {
            self.load(&topic);
        }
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
