use std::borrow::Cow;
use std::collections::BTreeSet;
use std::mem;
use std::sync::Arc;

use mars_core_proto::{FromCore, Kind};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::client::ClientId;
use super::line::line;
use super::outgoing::{ListSnapshot, Outgoing};

pub(super) struct Topic {
    pub(super) kind: Kind,
    pub(super) value: Arc<Value>,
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
            value: Arc::new(value),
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

pub(super) fn snapshot(name: &str, entry: &Topic) -> Option<Outgoing> {
    let seq = match entry.kind {
        Kind::Events => return None,
        Kind::Stream => None,
        Kind::State | Kind::List => Some(entry.seq),
    };
    let ready =
        (!entry.published && matches!(entry.kind, Kind::State | Kind::List)).then_some(false);
    if entry.kind == Kind::List {
        let list = Arc::clone(&entry.value);
        return Some(Outgoing::List(ListSnapshot::new(
            name, entry.seq, ready, list,
        )));
    }
    Some(Outgoing::Line(line(&FromCore::Snap {
        topic: name.into(),
        seq,
        ready,
        data: Cow::Borrowed(&entry.value),
        more: None,
    })))
}

pub(super) fn unknown_topic(topic: &str) {
    if topic.contains('/') {
        log::debug!("published to {topic}, which nobody follows now");
    } else {
        log::error!("published to an undeclared topic {topic}");
    }
}
