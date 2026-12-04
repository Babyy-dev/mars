use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::util::py;

const MODS: [Modifier; 4] = [
    Modifier {
        bit: 64,
        config: "SUPER",
        cap: "Super",
    },
    Modifier {
        bit: 4,
        config: "CTRL",
        cap: "Ctrl",
    },
    Modifier {
        bit: 8,
        config: "ALT",
        cap: "Alt",
    },
    Modifier {
        bit: 1,
        config: "SHIFT",
        cap: "Shift",
    },
];
const SUPER: i64 = 64;
const CTRL: i64 = 4;
const SHIFT: i64 = 1;
const LABELLED_CHORDS: [LabelledChord; 3] = [
    LabelledChord {
        held: SUPER | SHIFT,
        key: "code:201",
        label: "Copilot",
    },
    LabelledChord {
        held: SUPER | CTRL,
        key: "xf86touchpadtoggle",
        label: "Touchpad",
    },
    LabelledChord {
        held: SUPER | CTRL,
        key: "f24",
        label: "Touchpad",
    },
];
const KEY_NAMES: [(&str, &str); 35] = [
    ("return", "Enter"),
    ("grave", "`"),
    ("period", "."),
    ("comma", ","),
    ("slash", "/"),
    ("space", "Space"),
    ("backspace", "Backspace"),
    ("tab", "Tab"),
    ("escape", "Esc"),
    ("delete", "Delete"),
    ("print", "Print"),
    ("left", "←"),
    ("right", "→"),
    ("up", "↑"),
    ("down", "↓"),
    ("mouse:272", "Left drag"),
    ("mouse:273", "Right drag"),
    ("mouse:274", "Middle drag"),
    ("xf86audioraisevolume", "Volume Up"),
    ("xf86audiolowervolume", "Volume Down"),
    ("xf86audiomute", "Mute"),
    ("xf86audiomicmute", "Mic Mute"),
    ("xf86audioplay", "Play"),
    ("xf86audiopause", "Pause"),
    ("xf86audionext", "Next"),
    ("xf86audioprev", "Previous"),
    ("xf86monbrightnessup", "Brightness Up"),
    ("xf86monbrightnessdown", "Brightness Down"),
    ("xf86poweroff", "Power"),
    ("xf86touchpadtoggle", "Touchpad"),
    ("xf86kbdbrightnessup", "Keyboard Light Up"),
    ("xf86kbdbrightnessdown", "Keyboard Light Down"),
    ("xf86kbdlightonoff", "Keyboard Light"),
    ("xf86webcam", "Camera"),
    ("xf86display", "Screens"),
];
const DIGIT_ROW_KEYCODES: std::ops::RangeInclusive<i64> = 10..=19;
const MINUS_KEYCODE: i64 = 20;
const EQUALS_KEYCODE: i64 = 21;
static XF86_PARTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Z][a-z]*|\d+").expect("a constant pattern"));

struct Modifier {
    bit: i64,
    config: &'static str,
    cap: &'static str,
}

struct LabelledChord {
    held: i64,
    key: &'static str,
    label: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeyCombo {
    pub(crate) config: String,
    pub(crate) modifiers: Vec<String>,
    pub(crate) key: String,
}

impl KeyCombo {
    #[must_use]
    pub(crate) fn of(bind: &Value) -> Option<KeyCombo> {
        let flag = |k: &str| bind.get(k).is_some_and(py::truthy);
        if flag("release") || flag("submap") {
            return None;
        }
        let key = key_of(bind);
        if key.is_empty() || key.starts_with("switch:") {
            return None;
        }
        let lowered_key = lower(&key);
        let modmask = bind.get("modmask").and_then(Value::as_i64).unwrap_or(0);
        let held = |mask: i64| MODS.iter().filter(move |m| mask & m.bit != 0);
        let mut config: Vec<&str> = held(modmask).map(|m| m.config).collect();
        config.push(&lowered_key);
        let chord = LABELLED_CHORDS
            .iter()
            .find(|c| c.key == lowered_key && modmask & c.held == c.held);
        let (pressed, key) = match chord {
            Some(chord) => (modmask & !chord.held, chord.label.to_string()),
            None => (modmask, key_name(&key)),
        };
        Some(KeyCombo {
            config: config.join("+"),
            modifiers: held(pressed).map(|m| m.cap.to_string()).collect(),
            key,
        })
    }

    #[must_use]
    pub(crate) fn shown(&self) -> String {
        let mut caps = self.modifiers.clone();
        caps.push(self.key.clone());
        caps.join("+")
    }
}

#[must_use]
pub(super) fn modifier_cap(config: &str) -> Option<&'static str> {
    MODS.iter().find(|m| m.config == config).map(|m| m.cap)
}

fn lower(s: &str) -> String {
    if s.is_ascii() {
        s.to_ascii_lowercase()
    } else {
        s.to_lowercase()
    }
}

fn key_of(bind: &Value) -> String {
    let key = bind.get("key").and_then(Value::as_str).unwrap_or("");
    if !key.is_empty() {
        return key.to_string();
    }
    bind.get("keycode")
        .and_then(Value::as_i64)
        .filter(|code| *code != 0)
        .map_or_else(String::new, |code| format!("code:{code}"))
}

fn key_name(key: &str) -> String {
    let lowered = lower(key);
    if let Some(code) = lowered
        .strip_prefix("code:")
        .and_then(|c| c.parse::<i64>().ok())
    {
        match code {
            code if DIGIT_ROW_KEYCODES.contains(&code) => {
                return ((code - DIGIT_ROW_KEYCODES.start() + 1) % 10).to_string();
            }
            MINUS_KEYCODE => return "-".into(),
            EQUALS_KEYCODE => return "=".into(),
            _ => {}
        }
    }
    if let Some((_, name)) = KEY_NAMES.iter().find(|(n, _)| *n == lowered) {
        return name.to_string();
    }
    if lowered.starts_with("xf86") {
        let rest: String = key.chars().skip(4).collect();
        let parts: Vec<&str> = XF86_PARTS.find_iter(&rest).map(|m| m.as_str()).collect();
        return if parts.is_empty() {
            key.to_string()
        } else {
            parts.join(" ")
        };
    }
    if key.chars().count() == 1 {
        key.to_uppercase()
    } else {
        capitalize(key)
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f
            .to_uppercase()
            .chain(c.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn combo(modmask: i64, key: &str, keycode: i64) -> KeyCombo {
        KeyCombo::of(&json!({"modmask": modmask, "key": key, "keycode": keycode}))
            .expect("a key binding")
    }

    #[test]
    fn digit_row_named_by_position() {
        let one = combo(65, "", 10);
        assert_eq!(one.config, "SUPER+SHIFT+code:10");
        assert_eq!(one.shown(), "Super+Shift+1");
        assert_eq!(combo(64, "", 19).key, "0");
        assert_eq!(combo(64, "", 18).key, "9");
    }

    #[test]
    fn a_labelled_key_hides_the_modifiers_it_sends() {
        let window = combo(73, "", 201);
        assert_eq!(window.config, "SUPER+ALT+SHIFT+code:201");
        assert_eq!(window.shown(), "Alt+Copilot");
        assert_eq!(combo(65, "", 201).shown(), "Copilot");
        assert_eq!(combo(68, "XF86TouchpadToggle", 0).shown(), "Touchpad");
        assert_eq!(combo(68, "F24", 0).shown(), "Touchpad");
    }

    #[test]
    fn unnamed_labelled_keys_split_into_words() {
        assert_eq!(combo(0, "XF86TouchpadOff", 0).key, "Touchpad Off");
    }

    #[test]
    fn releases_and_switches_are_not_keys() {
        assert!(KeyCombo::of(&json!({"key": "F24", "release": true})).is_none());
        assert!(KeyCombo::of(&json!({"key": "switch:on:Lid Switch"})).is_none());
    }
}
