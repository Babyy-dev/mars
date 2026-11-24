use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) const NOTE_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ArchiveNote {
    #[serde(default)]
    pub fraction: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Value>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub format: String,
}

impl ArchiveNote {
    #[must_use]
    pub(crate) fn progress(fraction: f64) -> ArchiveNote {
        ArchiveNote {
            fraction,
            ..ArchiveNote::default()
        }
    }

    #[must_use]
    pub(crate) fn read(note: Value) -> ArchiveNote {
        serde_json::from_value(note).unwrap_or_else(|error| {
            log::warn!("archives: a note from the archive tool didn't read: {error}");
            ArchiveNote::default()
        })
    }

    #[must_use]
    pub(crate) fn wire(&self) -> Value {
        serde_json::to_value(self).expect("a note is plain numbers, strings and json values")
    }

    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a share of a byte count, between 0 and the count"
    )]
    pub(crate) fn share_of(&self, total: u64) -> u64 {
        (self.fraction.clamp(0.0, 1.0) * total as f64) as u64
    }
}

#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "a progress fraction needs no more than f64's 52 bits"
)]
pub(crate) fn fraction_of(done: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    (done as f64 / total as f64).min(1.0)
}

pub(crate) struct Ticker {
    noted_at: Instant,
    sent: f64,
}

impl Ticker {
    #[must_use]
    pub(crate) fn new() -> Ticker {
        Ticker {
            noted_at: Instant::now(),
            sent: 0.0,
        }
    }

    pub(crate) fn due(&mut self, fraction: f64) -> bool {
        if self.noted_at.elapsed() < NOTE_EVERY || fraction <= self.sent {
            return false;
        }
        self.noted_at = Instant::now();
        self.sent = fraction;
        true
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_note_without_a_share_keeps_its_entries() {
        let note = ArchiveNote::read(json!({"entries": [["a.txt"]], "format": "ZIP"}));
        assert_eq!(
            note,
            ArchiveNote {
                entries: vec![json!(["a.txt"])],
                format: "ZIP".into(),
                ..ArchiveNote::default()
            }
        );
    }

    #[test]
    fn a_ticker_speaks_only_when_its_time_and_the_share_grew() {
        let mut ticker = Ticker::new();
        assert!(!ticker.due(0.5));
        ticker.noted_at -= NOTE_EVERY;
        assert!(ticker.due(0.5));
        ticker.noted_at -= NOTE_EVERY;
        assert!(!ticker.due(0.5));
        assert!(ticker.due(0.6));
    }
}
