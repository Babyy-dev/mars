use std::borrow::Cow;
use std::sync::Arc;

use mars_core_proto::{FromCore, ListOp};
use serde_json::Value;

use super::line::{Line, line};

const PART_BYTES: usize = 256 * 1024;
const LONGEST_LINE: usize = 1024 * 1024;
const SAMPLED_ROWS: usize = 16;

#[derive(Clone)]
pub(super) enum Outgoing {
    Line(Line),
    List(ListSnapshot),
}

#[derive(Clone)]
pub(super) struct ListSnapshot {
    topic: Arc<str>,
    seq: u64,
    ready: Option<bool>,
    list: Arc<Value>,
    rows_per_part: usize,
}

pub(super) struct Part {
    pub(super) line: Vec<u8>,
    pub(super) sent: usize,
    pub(super) last: bool,
}

impl ListSnapshot {
    pub(super) fn new(topic: &str, seq: u64, ready: Option<bool>, list: Arc<Value>) -> Self {
        let rows_per_part = rows_per_part(rows_in(&list));
        ListSnapshot {
            topic: topic.into(),
            seq,
            ready,
            list,
            rows_per_part,
        }
    }

    pub(super) fn is_of(&self, topic: &str) -> bool {
        &*self.topic == topic
    }

    pub(super) fn is_same(&self, other: &ListSnapshot) -> bool {
        Arc::ptr_eq(&self.list, &other.list) && self.seq == other.seq && self.topic == other.topic
    }

    pub(super) fn part_after(&self, sent: usize) -> Part {
        let rows = rows_in(&self.list);
        let mut count = self.rows_per_part.min(rows.len() - sent);
        loop {
            let line = self.part_line(rows, sent, count);
            if line.len() <= LONGEST_LINE || count <= 1 {
                return Part {
                    line,
                    sent: sent + count,
                    last: sent + count == rows.len(),
                };
            }
            count /= 2;
        }
    }

    fn part_line(&self, rows: &[Value], sent: usize, count: usize) -> Vec<u8> {
        let part = &rows[sent..sent + count];
        let more = (sent + count < rows.len()).then_some(true);
        let msg = if sent == 0 {
            FromCore::Snap {
                topic: Cow::Borrowed(&*self.topic),
                seq: Some(self.seq),
                ready: self.ready,
                data: Cow::Owned(Value::Array(part.to_vec())),
                more,
            }
        } else {
            FromCore::Rows {
                topic: Cow::Borrowed(&*self.topic),
                seq: self.seq,
                data: Cow::Borrowed(part),
                more,
            }
        };
        msg.to_line()
    }
}

pub(super) fn list_change(topic: &str, seq: u64, ops: Vec<ListOp>, list: &Arc<Value>) -> Outgoing {
    let snapshot = || Outgoing::List(ListSnapshot::new(topic, seq, None, Arc::clone(list)));
    if matches!(ops.as_slice(), [ListOp::Reset { .. }]) {
        return snapshot();
    }
    let change = line(&FromCore::List {
        topic: topic.into(),
        seq,
        ops: Cow::Owned(ops),
    });
    if change.len() > LONGEST_LINE {
        return snapshot();
    }
    Outgoing::Line(change)
}

pub(super) fn rows_in(list: &Value) -> &[Value] {
    list.as_array().map_or(&[], Vec::as_slice)
}

fn rows_per_part(rows: &[Value]) -> usize {
    let sample = &rows[..rows.len().min(SAMPLED_ROWS)];
    let sampled_bytes: usize = sample
        .iter()
        .map(|row| serde_json::to_vec(row).map_or(0, |bytes| bytes.len()))
        .sum();
    let average = sampled_bytes.div_ceil(sample.len().max(1)).max(1);
    (PART_BYTES / average).max(1)
}
