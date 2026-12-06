use serde_json::{Value, json};

use super::choice::{Choice, Restart};
use super::devices::{self, Device};
use super::facts::Facts;

const RESTART: &str = "Restart to finish changing drivers.";
const ALL_BUILT_IN: &str = "Everything here works with the drivers built into Mars.";
const ONE_RECOMMENDED: &str = "One driver is recommended for this computer.";

#[must_use]
pub(super) fn page(facts: &Facts) -> Value {
    let devices = devices::devices(facts);
    let restart = devices
        .iter()
        .flat_map(|device| &device.choices)
        .map(|choice| choice.restart)
        .max()
        .unwrap_or(Restart::None);
    let mut value = json!({
        "ready": true,
        "summary": summary(&devices, restart),
        "online": facts.online,
        "restart": restart.as_str(),
        "groups": devices::groups_json(&devices),
    });
    if let (Some(page), Value::Object(trial)) = (
        value.as_object_mut(),
        facts.trial.to_json(facts.trial_bound()),
    ) {
        page.extend(trial);
    }
    value
}

#[must_use]
pub(super) fn chosen(facts: &Facts, device_id: &str, choice_id: &str) -> Option<Choice> {
    devices::devices(facts)
        .into_iter()
        .find(|device| device.id == device_id)?
        .choices
        .into_iter()
        .find(|choice| choice.id == choice_id)
}

fn summary(devices: &[Device], restart: Restart) -> String {
    if restart != Restart::None {
        return RESTART.to_string();
    }
    let waiting = devices
        .iter()
        .flat_map(|device| &device.choices)
        .filter(|choice| choice.waits_to_be_chosen())
        .count();
    match waiting {
        0 => ALL_BUILT_IN.to_string(),
        1 => ONE_RECOMMENDED.to_string(),
        many => format!("{many} drivers are recommended for this computer."),
    }
}
