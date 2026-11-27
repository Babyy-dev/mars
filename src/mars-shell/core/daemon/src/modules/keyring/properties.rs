use std::collections::HashMap;

use zbus::zvariant::OwnedValue;

#[derive(Debug, Default)]
pub(super) struct Properties {
    pub title: Option<String>,
    pub message: Option<String>,
    pub description: Option<String>,
    pub warning: Option<String>,
    pub choice_label: Option<String>,
    pub choice_chosen: bool,
    pub password_new: bool,
    pub continue_label: Option<String>,
    pub cancel_label: Option<String>,
}

fn text(value: &OwnedValue) -> Option<String> {
    <&str>::try_from(value)
        .ok()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(String::from)
}

impl Properties {
    pub(super) fn update(&mut self, changed: &HashMap<String, OwnedValue>) {
        for (name, value) in changed {
            match name.as_str() {
                "title" => self.title = text(value),
                "message" => self.message = text(value),
                "description" => self.description = text(value),
                "warning" => self.warning = text(value),
                "choice-label" => self.choice_label = text(value),
                "choice-chosen" => self.choice_chosen = bool::try_from(value).unwrap_or_default(),
                "password-new" => self.password_new = bool::try_from(value).unwrap_or_default(),
                "continue-label" => self.continue_label = text(value),
                "cancel-label" => self.cancel_label = text(value),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn owned(value: &Value<'_>) -> OwnedValue {
        value.try_to_owned().unwrap()
    }

    #[test]
    fn changes_add_up_and_empty_text_clears() {
        let mut properties = Properties::default();
        properties.update(&HashMap::from([
            ("choice-chosen".to_string(), owned(&Value::from(true))),
            (
                "warning".to_string(),
                owned(&Value::from("The unlock password was incorrect")),
            ),
        ]));
        assert!(properties.choice_chosen);
        properties.update(&HashMap::from([(
            "warning".to_string(),
            owned(&Value::from("")),
        )]));
        assert_eq!(properties.warning, None);
        assert!(properties.choice_chosen);
    }
}
