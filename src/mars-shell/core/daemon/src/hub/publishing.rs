use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Instant;

use mars_core_proto::{FromCore, ListOp, list, patch};
use serde_json::Value;

use super::client::{Client, ClientId};
use super::follower::{FollowedTopics, followed};
use super::held_ui_event::{HOLD_UI, HeldUiEvent};
use super::hub_handle::Hub;
use super::inner::first_publish;
use super::line::line;
use super::topic::{Topic, unknown_topic};

impl Hub {
    pub(crate) fn set_state(&self, topic: &str, mut value: Value) {
        patch::normalize(&mut value);
        let mut hub = self.lock();
        let hub = &mut *hub;
        let Some(entry) = hub.topics.get_mut(topic) else {
            return unknown_topic(topic);
        };
        if !entry.published {
            entry.value = value;
            return first_publish(hub, topic);
        }
        let Some(change) = patch::diff(&entry.value, &value) else {
            return;
        };
        entry.value = value;
        entry.seq += 1;
        followed(&hub.followers, topic);
        if entry.subs.is_empty() {
            return;
        }
        let msg = line(&FromCore::Set {
            topic: topic.into(),
            seq: entry.seq,
            data: Cow::Owned(change),
        });
        for id in &entry.subs {
            if let Some(connection) = hub.clients.get(id) {
                connection.out.push_change(topic, Arc::clone(&msg));
            }
        }
    }

    pub(crate) fn merge_state(&self, topic: &str, change: &Value) {
        let Some(mut value) = self.get(topic) else {
            return unknown_topic(topic);
        };
        patch::apply(&mut value, change);
        self.set_state(topic, value);
    }

    pub(crate) fn set_list(&self, topic: &str, mut rows: Vec<Value>) {
        for row in &mut rows {
            patch::normalize(row);
        }
        let mut hub = self.lock();
        let hub = &mut *hub;
        let Some(entry) = hub.topics.get_mut(topic) else {
            return unknown_topic(topic);
        };
        if !entry.published {
            entry.value = Value::Array(rows);
            return first_publish(hub, topic);
        }
        let old = match &entry.value {
            Value::Array(old_rows) => old_rows.as_slice(),
            _ => &[],
        };
        let ops: Vec<ListOp> = list::diff(old, &rows);
        if ops.is_empty() {
            return;
        }
        entry.value = Value::Array(rows);
        queue_list_ops(entry, topic, ops, &hub.followers, &hub.clients);
    }

    pub(crate) fn merge_rows(&self, topic: &str, changes: &BTreeMap<String, Value>) {
        let mut hub = self.lock();
        let hub = &mut *hub;
        let Some(entry) = hub.topics.get_mut(topic) else {
            return unknown_topic(topic);
        };
        if !entry.published {
            return;
        }
        let Value::Array(rows) = &mut entry.value else {
            return;
        };
        let ops: Vec<ListOp> = changes
            .iter()
            .filter_map(|(id, change)| merged_row(rows, id, change))
            .collect();
        if ops.is_empty() {
            return;
        }
        queue_list_ops(entry, topic, ops, &hub.followers, &hub.clients);
    }

    pub(crate) fn set_val(&self, topic: &str, value: Value) {
        let mut hub = self.lock();
        let hub = &mut *hub;
        let Some(entry) = hub.topics.get_mut(topic) else {
            return unknown_topic(topic);
        };
        entry.value = value;
        for id in &entry.subs {
            if let Some(connection) = hub.clients.get(id) {
                connection.out.push_val(topic, entry.value.clone());
            }
        }
    }

    pub(crate) fn emit(&self, channel: &str, ev: &str, data: Value) {
        let mut hub = self.lock();
        let Some(entry) = hub.topics.get(channel) else {
            return unknown_topic(channel);
        };
        let msg = line(&FromCore::Ev {
            channel: channel.into(),
            ev: ev.into(),
            data: Cow::Owned(data),
        });
        if channel == "ui" {
            let active_ui = hub
                .ui
                .filter(|ui| entry.subs.contains(ui))
                .and_then(|ui| hub.clients.get(&ui));
            if let Some(connection) = active_ui {
                connection.out.push(msg);
                return;
            }
            hub.held_ui.push_back(HeldUiEvent {
                at: Instant::now(),
                line: msg,
                name: ev.to_string(),
            });
            drop(hub);
            self.expire_held_later();
            return;
        }
        for id in &entry.subs {
            if let Some(connection) = hub.clients.get(id) {
                connection.out.push(Arc::clone(&msg));
            }
        }
    }

    fn expire_held_later(&self) {
        let shared = self.clone();
        crate::stall::spawn("core", async move {
            tokio::time::sleep(HOLD_UI).await;
            let mut hub = shared.lock();
            while let Some(held) = hub.held_ui.front() {
                if held.at.elapsed() < HOLD_UI {
                    break;
                }
                log::info!(
                    "no ui came within {} s: dropped {}",
                    HOLD_UI.as_secs(),
                    held.name
                );
                hub.held_ui.pop_front();
            }
        });
    }
}

fn merged_row(rows: &mut [Value], id: &str, change: &Value) -> Option<ListOp> {
    let at = rows.iter().position(|row| list::id_of(row) == Some(id))?;
    let was = rows[at].clone();
    patch::apply(&mut rows[at], change);
    let set = patch::diff(&was, &rows[at])?;
    Some(ListOp::Update {
        at,
        id: id.to_string(),
        set,
    })
}

fn queue_list_ops(
    entry: &mut Topic,
    topic: &str,
    ops: Vec<ListOp>,
    followers: &[FollowedTopics],
    clients: &HashMap<ClientId, Client>,
) {
    entry.seq += 1;
    followed(followers, topic);
    if entry.subs.is_empty() {
        return;
    }
    let msg = line(&FromCore::List {
        topic: topic.into(),
        seq: entry.seq,
        ops: Cow::Owned(ops),
    });
    for id in &entry.subs {
        if let Some(connection) = clients.get(id) {
            connection.out.push_change(topic, Arc::clone(&msg));
        }
    }
}
