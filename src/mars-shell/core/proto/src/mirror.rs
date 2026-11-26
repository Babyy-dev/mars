use std::collections::HashMap;

use serde_json::Value;

use crate::msg::{FromCore, Msg};
use crate::{list, patch};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Topic {
    pub seq: Option<u64>,
    pub value: Value,
    pub ready: bool,
    pub parts_due: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    pub topic: String,
    pub why: String,
}

#[derive(Default, Debug)]
pub struct Mirror {
    pub topics: HashMap<String, Topic>,
}

impl Mirror {
    #[must_use]
    pub fn new() -> Mirror {
        Mirror::default()
    }

    #[must_use]
    pub fn get(&self, topic: &str) -> Option<&Value> {
        self.topics.get(topic).map(|state| &state.value)
    }

    #[must_use]
    pub fn ready(&self, topic: &str) -> bool {
        self.topics.get(topic).is_some_and(|state| state.ready)
    }

    pub fn apply(&mut self, msg: &Msg) -> Result<Option<String>, Gap> {
        match msg {
            FromCore::Snap {
                topic,
                seq,
                ready,
                data,
                more,
            } => {
                let parts_due = more.unwrap_or(false);
                self.topics.insert(
                    topic.to_string(),
                    Topic {
                        seq: *seq,
                        value: data.clone().into_owned(),
                        ready: ready.unwrap_or(true) && !parts_due,
                        parts_due,
                    },
                );
                Ok((!parts_due).then(|| topic.to_string()))
            }
            FromCore::Rows {
                topic,
                seq,
                data,
                more,
            } => self.append_part(topic, *seq, data, more.unwrap_or(false)),
            FromCore::Set { topic, seq, data } => {
                let state = self.state_at_next_seq(topic, *seq)?;
                patch::apply(&mut state.value, data);
                Ok(Some(topic.to_string()))
            }
            FromCore::List { topic, seq, ops } => {
                let state = self.state_at_next_seq(topic, *seq)?;
                let Value::Array(rows) = &mut state.value else {
                    return Err(Gap {
                        topic: topic.to_string(),
                        why: "not a list".into(),
                    });
                };
                list::apply(rows, ops).map_err(|why| Gap {
                    topic: topic.to_string(),
                    why: why.to_string(),
                })?;
                Ok(Some(topic.to_string()))
            }
            FromCore::Val { topic, data } => {
                self.topics.insert(
                    topic.to_string(),
                    Topic {
                        seq: None,
                        value: data.clone().into_owned(),
                        ready: true,
                        parts_due: false,
                    },
                );
                Ok(Some(topic.to_string()))
            }
            _ => Ok(None),
        }
    }

    fn append_part(
        &mut self,
        topic: &str,
        seq: u64,
        part: &[Value],
        more: bool,
    ) -> Result<Option<String>, Gap> {
        let state = self.snapshot_with_parts_due(topic, seq)?;
        if let Value::Array(rows) = &mut state.value {
            rows.extend(part.iter().cloned());
        }
        state.parts_due = more;
        state.ready = !more;
        Ok((!more).then(|| topic.to_string()))
    }

    fn snapshot_with_parts_due(&mut self, topic: &str, seq: u64) -> Result<&mut Topic, Gap> {
        let gap = |why: String| Gap {
            topic: topic.to_string(),
            why,
        };
        let state = self
            .topics
            .get_mut(topic)
            .ok_or_else(|| gap("rows before their snapshot".into()))?;
        match state.seq {
            Some(snapped) if snapped == seq && state.parts_due => Ok(state),
            snapped => Err(gap(format!("rows of seq {seq} on {snapped:?}"))),
        }
    }

    fn state_at_next_seq(&mut self, topic: &str, seq: u64) -> Result<&mut Topic, Gap> {
        let gap = |why: String| Gap {
            topic: topic.to_string(),
            why,
        };
        let state = self
            .topics
            .get_mut(topic)
            .ok_or_else(|| gap("a change before any snapshot".into()))?;
        match state.seq {
            _ if state.parts_due => Err(gap(format!("seq {seq} while parts are due"))),
            Some(last) if seq == last + 1 => {
                state.seq = Some(seq);
                Ok(state)
            }
            last => Err(gap(format!("seq {seq} after {last:?}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::borrow::Cow;

    #[test]
    fn a_seq_gap_is_reported() {
        let mut m = Mirror::new();
        m.apply(&FromCore::Snap {
            topic: "a".into(),
            seq: Some(4),
            ready: Some(false),
            data: Cow::Owned(json!({})),
            more: None,
        })
        .unwrap();
        assert!(!m.ready("a"));
        m.apply(&FromCore::Set {
            topic: "a".into(),
            seq: 5,
            data: Cow::Owned(json!({"x":1})),
        })
        .unwrap();
        assert_eq!(m.get("a"), Some(&json!({"x":1})));
        let gap = m.apply(&FromCore::Set {
            topic: "a".into(),
            seq: 7,
            data: Cow::Owned(json!({})),
        });
        assert!(gap.is_err());
    }

    #[test]
    fn rows_extend_their_snapshot_and_only_theirs() {
        let mut m = Mirror::new();
        m.apply(&FromCore::Snap {
            topic: "l".into(),
            seq: Some(2),
            ready: None,
            data: Cow::Owned(json!([{"id": "a"}])),
            more: Some(true),
        })
        .unwrap();
        m.apply(&FromCore::Rows {
            topic: "l".into(),
            seq: 2,
            data: Cow::Owned(vec![json!({"id": "b"})]),
            more: None,
        })
        .unwrap();
        assert_eq!(m.get("l"), Some(&json!([{"id": "a"}, {"id": "b"}])));
        assert!(m.ready("l"));
        let stale = m.apply(&FromCore::Rows {
            topic: "l".into(),
            seq: 1,
            data: Cow::Owned(vec![json!({"id": "c"})]),
            more: None,
        });
        assert!(stale.is_err());
    }

    #[test]
    fn a_list_is_whole_only_at_its_last_part_and_takes_no_change_before() {
        let mut m = Mirror::new();
        let first = m.apply(&FromCore::Snap {
            topic: "l".into(),
            seq: Some(2),
            ready: None,
            data: Cow::Owned(json!([{"id": "a"}])),
            more: Some(true),
        });
        assert_eq!(first, Ok(None));
        assert!(!m.ready("l"));
        let early = m.apply(&FromCore::List {
            topic: "l".into(),
            seq: 3,
            ops: Cow::Owned(vec![]),
        });
        assert!(early.is_err());
    }
}
