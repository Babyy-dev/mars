use std::borrow::Cow;
use std::collections::BTreeSet;
use std::mem;

use mars_core_proto::{FromCore, Kind};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::client::ClientId;
use super::line::{Line, line};

pub(super) struct Topic {
    pub(super) kind: Kind,
    pub(super) value: Value,
    pub(super) seq: u64,
    pub(super) subs: BTreeSet<ClientId>,
    pub(super) owner: String,
    pub(super) published: bool,
    pub(super) dynamic: bool,
    subscribed: watch::Sender<bool>,
}

impl Topic {
    pub(super) fn new(kind: Kind, owner: &str, published: bool, dynamic: bool) -> Topic {
        let value = match kind {
            Kind::State => json!({}),
            Kind::List => json!([]),
            Kind::Stream | Kind::Events => Value::Null,
        };
        Topic {
            kind,
            value,
            seq: 0,
            subs: BTreeSet::new(),
            owner: owner.to_string(),
            published,
            dynamic,
            subscribed: watch::Sender::new(false),
        }
    }

    pub(super) fn add_subscriber(&mut self, client: ClientId) {
        self.subs.insert(client);
        self.subscribed
            .send_if_modified(|any| !mem::replace(any, true));
    }

    pub(super) fn remove_subscriber(&mut self, client: ClientId) {
        self.subs.remove(&client);
        let any = !self.subs.is_empty();
        self.subscribed
            .send_if_modified(|was| mem::replace(was, any) != any);
    }

    pub(super) fn watch_subscribed(&self) -> watch::Receiver<bool> {
        self.subscribed.subscribe()
    }
}

pub(super) fn snap_line(name: &str, entry: &Topic) -> Option<Line> {
    let seq = match entry.kind {
        Kind::Events => return None,
        Kind::Stream => None,
        Kind::State | Kind::List => Some(entry.seq),
    };
    let ready =
        (!entry.published && matches!(entry.kind, Kind::State | Kind::List)).then_some(false);
    Some(line(&FromCore::Snap {
        topic: name.into(),
        seq,
        ready,
        data: Cow::Borrowed(&entry.value),
    }))
}

pub(super) fn unknown_topic(topic: &str) {
    if topic.contains('/') {
        log::debug!("published to {topic}, which nobody follows now");
    } else {
        log::error!("published to an undeclared topic {topic}");
    }
}
