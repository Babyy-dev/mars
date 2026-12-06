use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use super::pci_function;

pub(super) const TRIAL: &str = "trial";
pub(super) const OFF: &str = "off";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Trial {
    pub(super) address: String,
    pub(super) to: String,
    pub(super) from: String,
    pub(super) boots: u32,
    pub(super) started: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OffReason {
    Unkept,
    SessionFailed,
    NoModule,
    ByHand,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Off {
    pub(super) why: OffReason,
    pub(super) kernel: Option<String>,
    pub(super) at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TrialState {
    pub(super) trial: Option<Trial>,
    pub(super) off: Option<Off>,
}

impl TrialState {
    #[must_use]
    pub(super) fn read(folder: &Path) -> TrialState {
        TrialState {
            trial: fs::read_to_string(folder.join(TRIAL))
                .ok()
                .and_then(|text| Trial::parse(&text)),
            off: fs::read_to_string(folder.join(OFF))
                .ok()
                .and_then(|text| Off::parse(&text)),
        }
    }

    #[must_use]
    pub(super) fn bound(&self, driver_of: impl Fn(&str) -> Option<String>) -> bool {
        self.trial
            .as_ref()
            .is_some_and(|trial| driver_of(&trial.address).as_deref() == Some(trial.to.as_str()))
    }

    #[must_use]
    pub(super) fn to_json(&self, bound: bool) -> Value {
        json!({
            "trial": self.trial.as_ref().map(|trial| trial.to_json(bound)),
            "off": self.off.as_ref().map(Off::to_json),
        })
    }
}

impl Trial {
    #[must_use]
    pub(super) fn parse(text: &str) -> Option<Trial> {
        Some(Trial {
            address: field(text, "device").filter(|value| !value.is_empty())?,
            to: field(text, "to").filter(|value| !value.is_empty())?,
            from: field(text, "from").unwrap_or_default(),
            boots: field(text, "boots").and_then(|value| value.parse().ok())?,
            started: field(text, "started").and_then(|value| value.parse().ok())?,
        })
    }

    #[must_use]
    pub(super) fn device_id(&self) -> String {
        pci_function::id_of(&self.address)
    }

    fn to_json(&self, bound: bool) -> Value {
        json!({
            "device": self.device_id(),
            "to": self.to,
            "from": self.from,
            "boots": self.boots,
            "started": self.started,
            "bound": bound,
        })
    }
}

impl Off {
    #[must_use]
    pub(super) fn parse(text: &str) -> Option<Off> {
        Some(Off {
            why: OffReason::of(&field(text, "why")?)?,
            kernel: field(text, "kernel").filter(|value| !value.is_empty()),
            at: field(text, "at").and_then(|value| value.parse().ok())?,
        })
    }

    fn to_json(&self) -> Value {
        json!({"why": self.why.as_str(), "kernel": self.kernel, "at": self.at})
    }
}

impl OffReason {
    fn of(why: &str) -> Option<OffReason> {
        match why {
            "unkept" => Some(OffReason::Unkept),
            "session_failed" => Some(OffReason::SessionFailed),
            "no_module" => Some(OffReason::NoModule),
            "by_hand" => Some(OffReason::ByHand),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            OffReason::Unkept => "unkept",
            OffReason::SessionFailed => "session_failed",
            OffReason::NoModule => "no_module",
            OffReason::ByHand => "by_hand",
        }
    }
}

fn field(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(name, _)| name.trim() == key)
        .map(|(_, value)| value.trim().to_string())
        .next_back()
}
