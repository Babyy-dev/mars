use serde_json::Value;
use serde_json::json;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Step {
    pub verb: String,
    pub args: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct FailureNotice {
    pub app: String,
    pub summary: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Act {
    pub steps: Vec<Step>,
    pub on_fail: Option<FailureNotice>,
}

impl Act {
    #[must_use]
    pub(super) fn nothing() -> Act {
        Act::default()
    }

    #[must_use]
    pub(super) fn command(verb: &str, args: Value) -> Act {
        Act::nothing().then(verb, args)
    }

    #[must_use]
    pub(super) fn focus_window(address: &str) -> Act {
        Act::command("hypr.focus_window", json!({"address": address}))
    }

    #[must_use]
    pub(super) fn copy(text: &str) -> Act {
        Act::command("clipboard.copy", json!({"text": text}))
    }

    #[must_use]
    pub(super) fn open_panel(panel: &str, args: &[&str]) -> Act {
        Act::command(OPEN_PANEL, json!({"panel": panel, "args": args}))
    }

    #[must_use]
    pub(super) fn then(mut self, verb: &str, args: Value) -> Act {
        self.steps.push(Step {
            verb: verb.to_string(),
            args,
        });
        self
    }

    #[must_use]
    pub(super) fn notify_failure(mut self, app: &str, summary: String) -> Act {
        self.on_fail = Some(FailureNotice {
            app: app.to_string(),
            summary,
        });
        self
    }

    #[must_use]
    pub(super) fn wire(&self) -> Value {
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(|s| json!({"do": s.verb, "args": s.args}))
            .collect();
        match &self.on_fail {
            Some(notice) => {
                json!({"steps": steps, "on_fail": {"app": notice.app, "summary": notice.summary}})
            }
            None => json!({"steps": steps}),
        }
    }
}

pub(super) const OPEN_PANEL: &str = "ui.open";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LevelAct {
    Volume,
    Brightness,
}

impl LevelAct {
    #[must_use]
    pub(super) fn to_percent(self, percent: u8) -> Act {
        let fraction = f64::from(percent) / 100.0;
        match self {
            LevelAct::Volume => {
                Act::command("audio.set", json!({"kind": "sink", "volume": fraction}))
            }
            LevelAct::Brightness => Act::command("display.brightness", json!({"set": fraction})),
        }
    }
}
