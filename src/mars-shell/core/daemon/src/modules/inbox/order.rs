use std::cmp::Ordering;

use serde_json::json;

use super::Reader;
use super::acting::string_list;
use crate::mailbox::{Cmd, CmdError};

const SHORTCUT_KEYS: [&str; 10] = ["`", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

fn place(order: &[String], service: &str) -> usize {
    order
        .iter()
        .position(|named| named == service)
        .unwrap_or(order.len())
}

pub(super) fn in_order(order: &[String], one: &str, other: &str) -> Ordering {
    (place(order, one), one).cmp(&(place(order, other), other))
}

pub(super) fn shortcut(position: usize) -> &'static str {
    SHORTCUT_KEYS.get(position).copied().unwrap_or("")
}

fn reordered(given: &[String], before: &[String]) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    for service in given.iter().chain(before) {
        if !order.contains(service) {
            order.push(service.clone());
        }
    }
    order
}

impl Reader {
    pub(super) fn reorder(&mut self, cmd: Cmd) {
        if cmd.args.get("services").is_none() {
            return cmd.reply.err(CmdError::bad_request(
                "services: the accounts in their new order".into(),
            ));
        }
        let given = match string_list(&cmd, "services") {
            Ok(given) => given,
            Err(refusal) => return cmd.reply.err(refusal),
        };
        cmd.reply.ok(json!({}));
        let order = reordered(&given, &self.order);
        if order == self.order {
            return;
        }
        self.order = order;
        self.remember();
        self.publish_services();
        self.publish_recent();
    }

    pub(super) fn forget_place(&mut self, service: &str) {
        self.order.retain(|named| named != service);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn named_accounts_go_first_and_the_rest_by_name() {
        let order = names(&["Slack", "WhatsApp"]);
        let mut services = vec!["Gmail", "WhatsApp", "Telegram", "Slack"];
        services.sort_by(|a, b| in_order(&order, a, b));
        assert_eq!(services, ["Slack", "WhatsApp", "Gmail", "Telegram"]);
        services.sort_by(|a, b| in_order(&[], a, b));
        assert_eq!(services, ["Gmail", "Slack", "Telegram", "WhatsApp"]);
    }

    #[test]
    fn a_new_order_keeps_accounts_it_left_out_after_it() {
        let before = names(&["Slack", "Telegram", "WhatsApp"]);
        assert_eq!(
            reordered(&names(&["WhatsApp", "Slack", "WhatsApp"]), &before),
            names(&["WhatsApp", "Slack", "Telegram"])
        );
    }

    #[test]
    fn shortcuts_run_from_the_backtick_to_nine() {
        let keys: Vec<&str> = (0..12).map(shortcut).collect();
        assert_eq!(
            keys,
            ["`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "", ""]
        );
    }
}
