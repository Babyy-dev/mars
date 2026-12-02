use serde_json::{Value, json};

use crate::modules::arrangement::device_screen::{ScreenRow, screen_json};

#[derive(Debug, Default)]
pub(super) enum Pairing {
    #[default]
    Closed,
    Opening {
        generation: u64,
    },
    Open {
        rows: Vec<String>,
        closes_at: u64,
        asking: Option<Asking>,
    },
    Ended {
        rows: Vec<String>,
        asking: Option<Asking>,
        why: Ending,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    Paired,
    Declined,
    Expired,
    Failed,
}

impl Ending {
    fn word(self) -> &'static str {
        match self {
            Ending::Paired => "paired",
            Ending::Declined => "declined",
            Ending::Expired => "expired",
            Ending::Failed => "failed",
        }
    }
}

#[derive(Debug)]
pub(super) struct Asking {
    pub name: String,
    pub model: String,
    pub screen: Option<Value>,
    pub answer: Option<bool>,
}

impl Asking {
    pub(super) fn new(name: String, model: String, screen: ScreenRow) -> Asking {
        Asking {
            name,
            model,
            screen: screen_json(screen),
            answer: None,
        }
    }

    pub(super) fn json(&self) -> Value {
        json!({
            "name": self.name,
            "model": self.model,
            "screen": self.screen,
            "answered": self.answer == Some(true),
        })
    }
}

impl Pairing {
    pub(super) fn is_closed_or_ended(&self) -> bool {
        matches!(self, Pairing::Closed | Pairing::Ended { .. })
    }

    pub(super) fn service_may_hold_it(&self) -> bool {
        match self {
            Pairing::Open { .. } => true,
            Pairing::Ended { why, .. } => *why != Ending::Paired,
            Pairing::Closed | Pairing::Opening { .. } => false,
        }
    }

    pub(super) fn end(&mut self, why: Ending) {
        let (rows, asking) = match std::mem::take(self) {
            Pairing::Open { rows, asking, .. } | Pairing::Ended { rows, asking, .. } => {
                (rows, asking)
            }
            Pairing::Closed | Pairing::Opening { .. } => (Vec::new(), None),
        };
        *self = Pairing::Ended { rows, asking, why };
    }

    pub(super) fn json(&self) -> Value {
        match self {
            Pairing::Closed => Value::Null,
            Pairing::Opening { .. } => {
                json!({"rows": [], "closes_at": 0, "asking": null, "ended": ""})
            }
            Pairing::Open {
                rows,
                closes_at,
                asking,
            } => json!({
                "rows": rows,
                "closes_at": closes_at,
                "asking": asking.as_ref().map(Asking::json),
                "ended": "",
            }),
            Pairing::Ended { rows, asking, why } => json!({
                "rows": rows,
                "closes_at": 0,
                "asking": asking.as_ref().map(Asking::json),
                "ended": why.word(),
            }),
        }
    }
}
