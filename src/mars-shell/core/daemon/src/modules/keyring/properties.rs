use std::collections::HashMap;

use zbus::zvariant::{OwnedValue, Value};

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

fn nested(value: Value<'static>) -> Value<'static> {
    Value::Value(Box::new(value))
}

impl Properties {
    #[must_use]
    pub(super) fn answer_changes(
        &self,
        password: Option<&str>,
    ) -> HashMap<&'static str, Value<'static>> {
        let mut changes =
            HashMap::from([("choice-chosen", nested(Value::from(self.choice_chosen)))]);
        if let Some(password) = password {
            let strength = i32::from(!password.is_empty());
            changes.insert("password-strength", nested(Value::from(strength)));
        }
        changes
    }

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

    fn nested_inside(changes: &HashMap<&str, Value<'static>>, name: &str) -> Value<'static> {
        match &changes[name] {
            Value::Value(inner) => inner.as_ref().try_clone().unwrap(),
            plain => panic!("{name} went out as {plain:?}, not as a variant in a variant"),
        }
    }

    #[test]
    fn a_password_answer_sends_its_strength_and_choice_each_in_a_variant() {
        let properties = Properties {
            choice_chosen: true,
            ..Properties::default()
        };
        let changes = properties.answer_changes(Some("correct horse"));
        assert_eq!(nested_inside(&changes, "choice-chosen"), Value::from(true));
        assert_eq!(
            nested_inside(&changes, "password-strength"),
            Value::from(1_i32)
        );
    }

    #[test]
    fn an_empty_password_is_strength_zero() {
        let changes = Properties::default().answer_changes(Some(""));
        assert_eq!(
            nested_inside(&changes, "password-strength"),
            Value::from(0_i32)
        );
    }

    #[test]
    fn a_confirm_answer_sends_no_strength() {
        let changes = Properties::default().answer_changes(None);
        assert_eq!(nested_inside(&changes, "choice-chosen"), Value::from(false));
        assert!(!changes.contains_key("password-strength"));
    }
}
