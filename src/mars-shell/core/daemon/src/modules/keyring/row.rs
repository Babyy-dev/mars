use serde::Serialize;
use serde_json::{Value, json};

use super::active::{Active, Kind};

pub(super) const PROMPT_KIND: &str = "auth";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Purpose {
    Unlock,
    Create,
    Change,
}

fn purpose(active: &Active) -> Purpose {
    match (
        active.properties.password_new,
        active.asked_existing_password,
    ) {
        (false, _) => Purpose::Unlock,
        (true, false) => Purpose::Create,
        (true, true) => Purpose::Change,
    }
}

#[must_use]
pub(super) fn fields(active: &Active, kind: Kind) -> Value {
    let properties = &active.properties;
    let ask =
        (kind == Kind::Password).then(|| json!({"echo": false, "new": properties.password_new}));
    let choice = properties
        .choice_label
        .as_ref()
        .map(|label| json!({"label": label, "chosen": properties.choice_chosen}));
    json!({
        "source": "keyring",
        "purpose": purpose(active),
        "title": properties.title,
        "message": properties.description.as_ref().or(properties.message.as_ref()),
        "keyring": active.learned.keyring,
        "requester": active.learned.requester,
        "continue": properties.continue_label,
        "cancel": properties.cancel_label,
        "phase": "asking",
        "ask": ask,
        "confirm": kind == Kind::Confirm,
        "blank_confirm": kind == Kind::Confirm && active.new_password_blank,
        "choice": choice,
        "error": properties.warning,
        "info": null,
        "failed": active.failed,
    })
}
