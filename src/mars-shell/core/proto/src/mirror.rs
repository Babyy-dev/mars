use std::collections::HashMap;

use serde_json::Value;

use crate::msg::{FromCore, Msg};
use crate::{list, patch};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Topic {
    pub seq: Option<u64>,
    pub value: Value,
    pub ready: bool,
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
            } => {
                let ready = ready.unwrap_or(true);
                self.topics.insert(
                    topic.to_string(),
                    Topic {
                        seq: *seq,
                        value: data.clone().into_owned(),
                        ready,
                    },
                );
                Ok(Some(topic.to_string()))
            }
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
                    },
                );
                Ok(Some(topic.to_string()))
            }
            _ => Ok(None),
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
}
