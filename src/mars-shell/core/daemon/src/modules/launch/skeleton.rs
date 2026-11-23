use std::time::Duration;

use super::pending_launch::PendingLaunch;
use crate::modules::hypr::socket;

const EVAL_TIMEOUT: Duration = Duration::from_millis(300);
const EVAL_OK: &str = "ok";
const PLUGIN: &str = "p";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Effect {
    Caption { token: String, text: String },
    Release { token: String },
}

impl Effect {
    fn code(&self) -> String {
        match self {
            Effect::Caption { token, text } => format!(
                "local {PLUGIN} = hl.plugin.mars_hyprskeleton; {PLUGIN}.set_caption({}, {})",
                lua_string(token),
                lua_string(text)
            ),
            Effect::Release { token } => format!(
                "local {PLUGIN} = hl.plugin.mars_hyprskeleton; {PLUGIN}.release({})",
                lua_string(token)
            ),
        }
    }
}

pub(super) enum Eval {
    Hyprland,
    #[cfg(test)]
    Recorded(std::sync::Arc<std::sync::Mutex<Vec<String>>>),
}

impl Eval {
    pub(super) async fn reserve(&self, launch: &PendingLaunch) -> bool {
        self.send(&reserve_code(launch)).await
    }

    pub(super) async fn apply(&self, effects: Vec<Effect>) {
        for effect in effects {
            self.send(&effect.code()).await;
        }
    }

    async fn send(&self, code: &str) -> bool {
        match self {
            Eval::Hyprland => socket::eval_within(code, EVAL_TIMEOUT)
                .await
                .is_ok_and(|answer| answer == EVAL_OK),
            #[cfg(test)]
            Eval::Recorded(sent) => {
                sent.lock().unwrap().push(code.to_string());
                true
            }
        }
    }
}

fn reserve_code(launch: &PendingLaunch) -> String {
    let token = lua_string(&launch.token);
    let icon = launch
        .identity
        .icon_path
        .as_deref()
        .map_or_else(|| "nil".to_string(), lua_string);
    let name = lua_string(&launch.identity.name);
    let pattern = lua_string(&class_pattern(&launch.identity.classes));
    format!(
        "local {PLUGIN} = hl.plugin and hl.plugin.mars_hyprskeleton; \
         if not {PLUGIN} then error('mars_hyprskeleton is not loaded') end; \
         local ok, why = {PLUGIN}.reserve({token}, nil, {icon}, {name}, false); \
         if not ok then error(tostring(why)) end; \
         ok, why = {PLUGIN}.claim_next({token}, {pattern}); \
         if not ok then {PLUGIN}.release({token}); error(tostring(why)) end"
    )
}

pub(super) fn lua_string(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for character in text.chars() {
        match character {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            control if control.is_ascii_control() => {
                let code = control as u8;
                literal.push('\\');
                literal
                    .extend([code / 100, code / 10 % 10, code % 10].map(|d| char::from(b'0' + d)));
            }
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

fn class_pattern(classes: &[String]) -> String {
    let alternatives: Vec<String> = classes
        .iter()
        .map(|class| class_alternative(class))
        .collect();
    format!("^(?:{})$", alternatives.join("|"))
}

fn class_alternative(class: &str) -> String {
    class
        .chars()
        .map(|character| match character {
            letter if letter.is_ascii_alphabetic() => format!(
                "[{}{}]",
                letter.to_ascii_lowercase(),
                letter.to_ascii_uppercase()
            ),
            '\\' | '^' | '$' | '.' | '|' | '?' | '*' | '+' | '(' | ')' | '[' | ']' | '{' | '}' => {
                format!("\\{character}")
            }
            other => other.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lua_string_escapes_quotes_backslashes_and_control_characters() {
        assert_eq!(lua_string("plain"), "\"plain\"");
        assert_eq!(lua_string("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(lua_string("x\ny\rz"), "\"x\\ny\\rz\"");
        assert_eq!(lua_string("a\0b\u{7}"), "\"a\\000b\\007\"");
        assert_eq!(lua_string("]] ); os.exit() --"), "\"]] ); os.exit() --\"");
        assert_eq!(lua_string("Café"), "\"Café\"");
    }

    #[test]
    fn the_pattern_is_anchored_case_blind_and_escapes_punctuation() {
        let classes = ["zen".to_string(), "a.b+c_d-e".to_string()];
        assert_eq!(
            class_pattern(&classes),
            "^(?:[zZ][eE][nN]|[aA]\\.[bB]\\+[cC]_[dD]-[eE])$"
        );
    }

    #[test]
    fn the_pattern_matches_what_it_says() {
        assert_eq!(class_alternative("(x)"), "\\([xX]\\)");
        assert_eq!(class_alternative("1[2]"), "1\\[2\\]");
    }
}
