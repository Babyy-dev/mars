use serde_json::{Value, json};

pub(super) const ANSWERED: &str = "drivers.note_answered";
pub(super) const KEEP: &str = "keep";
pub(super) const GO_BACK: &str = "back";
pub(super) const KEY: &str = "mars-drivers-trial";
const APP: &str = "Settings";
const ICON: &str = "com.marslinux.settings";
const CRITICAL_URGENCY: i64 = 2;

#[must_use]
pub(super) fn trial_note(bound: bool) -> Value {
    let (summary, body, actions) = if bound {
        (
            "Trying NVIDIA's driver. Keep it?",
            "Keep it if everything looks right. Otherwise go back to the built-in driver.",
            json!([[KEEP, "Keep"], [GO_BACK, "Go back"]]),
        )
    } else {
        (
            "NVIDIA's driver didn't start",
            "The built-in driver is still in use. Go back to remove NVIDIA's driver.",
            json!([[GO_BACK, "Go back"]]),
        )
    };
    json!({
        "app": APP,
        "summary": summary,
        "body": body,
        "icon": ICON,
        "key": KEY,
        "urgency": CRITICAL_URGENCY,
        "actions": actions,
        "answer_to": ANSWERED,
    })
}

#[must_use]
pub(super) fn answer(args: &Value) -> Option<&str> {
    args.get("key").and_then(Value::as_str)
}
