use std::borrow::Cow;
use std::collections::BTreeSet;

use mars_core_proto::{FromCore, Kind};
use serde_json::{Value, json};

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
        }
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
