use std::fmt;
use std::str::FromStr;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use thiserror::Error;

use crate::util::py;

pub(crate) const COMBO_SEPARATOR: &str = "+";
const SUPER_SHIFT: Modifiers = Modifiers(Modifier::Super.bit() | Modifier::Shift.bit());
const SUPER_CTRL: Modifiers = Modifiers(Modifier::Super.bit() | Modifier::Ctrl.bit());
const LABELLED_CHORDS: [LabelledChord; 3] = [
    LabelledChord {
        held: SUPER_SHIFT,
        key: "code:201",
        label: "Copilot",
    },
    LabelledChord {
        held: SUPER_CTRL,
        key: "xf86touchpadtoggle",
        label: "Touchpad",
    },
    LabelledChord {
        held: SUPER_CTRL,
        key: "f24",
        label: "Touchpad",
    },
];
const KEY_NAMES: [(&str, &str); 39] = [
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
    ("xf86calculator", "Calculator"),
    ("xf86touchpadon", "Touchpad On"),
    ("xf86touchpadoff", "Touchpad Off"),
    ("xf86rfkill", "RF Kill"),
];
const SWITCH: &str = "switch:";
const GESTURE: &str = "gesture:";
const DIGIT_ROW_KEYCODES: std::ops::RangeInclusive<i64> = 10..=19;
const MINUS_KEYCODE: i64 = 20;
const EQUALS_KEYCODE: i64 = 21;
static XF86_PARTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Z][a-z]*|\d+").expect("a constant pattern"));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Modifier {
    Super,
    Ctrl,
    Alt,
    Shift,
}

impl Modifier {
    const ALL: [Modifier; 4] = [
        Modifier::Super,
        Modifier::Ctrl,
        Modifier::Alt,
        Modifier::Shift,
    ];

    const fn bit(self) -> u32 {
        match self {
            Modifier::Super => 64,
            Modifier::Ctrl => 4,
            Modifier::Alt => 8,
            Modifier::Shift => 1,
        }
    }

    #[must_use]
    pub(crate) const fn config(self) -> &'static str {
        match self {
            Modifier::Super => "SUPER",
            Modifier::Ctrl => "CTRL",
            Modifier::Alt => "ALT",
            Modifier::Shift => "SHIFT",
        }
    }

    #[must_use]
    pub(crate) const fn cap(self) -> &'static str {
        match self {
            Modifier::Super => "Super",
            Modifier::Ctrl => "Ctrl",
            Modifier::Alt => "Alt",
            Modifier::Shift => "Shift",
        }
    }
}

#[derive(Debug, Error)]
#[error("{0} is not one of SUPER, CTRL, ALT and SHIFT")]
pub(crate) struct UnknownModifier(String);

impl FromStr for Modifier {
    type Err = UnknownModifier;

    fn from_str(config: &str) -> Result<Modifier, UnknownModifier> {
        Modifier::ALL
            .into_iter()
            .find(|modifier| modifier.config().eq_ignore_ascii_case(config))
            .ok_or_else(|| UnknownModifier(config.to_string()))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Modifiers(u32);

impl Modifiers {
    #[must_use]
    pub(crate) fn of(held: &[Modifier]) -> Modifiers {
        Modifiers(held.iter().fold(0, |mask, modifier| mask | modifier.bit()))
    }

    fn of_mask(modmask: i64) -> Modifiers {
        let held: Vec<Modifier> = Modifier::ALL
            .into_iter()
            .filter(|modifier| modmask & i64::from(modifier.bit()) != 0)
            .collect();
        Modifiers::of(&held)
    }

    #[must_use]
    pub(crate) fn contains(self, modifier: Modifier) -> bool {
        self.0 & modifier.bit() != 0
    }

    fn contains_all(self, other: Modifiers) -> bool {
        self.0 & other.0 == other.0
    }

    fn without(self, other: Modifiers) -> Modifiers {
        Modifiers(self.0 & !other.0)
    }

    pub(crate) fn held(self) -> impl Iterator<Item = Modifier> {
        Modifier::ALL
            .into_iter()
            .filter(move |modifier| self.contains(*modifier))
    }

    #[must_use]
    pub(crate) fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub(crate) fn caps(self) -> Vec<String> {
        self.held()
            .map(|modifier| modifier.cap().to_string())
            .collect()
    }
}

impl FromStr for Modifiers {
    type Err = UnknownModifier;

    fn from_str(config: &str) -> Result<Modifiers, UnknownModifier> {
        let held: Vec<Modifier> = config
            .split(COMBO_SEPARATOR)
            .filter(|name| !name.is_empty())
            .map(str::parse)
            .collect::<Result<_, _>>()?;
        Ok(Modifiers::of(&held))
    }
}

impl fmt::Display for Modifiers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.held().map(Modifier::config).collect();
        f.write_str(&names.join(COMBO_SEPARATOR))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Combo<'a> {
    pub(crate) modifiers: Modifiers,
    pub(crate) key: &'a str,
}

impl<'a> Combo<'a> {
    #[must_use]
    pub(crate) fn parsed(config: &'a str) -> Option<Combo<'a>> {
        let (held, key) = config.rsplit_once(COMBO_SEPARATOR).unwrap_or(("", config));
        if key.is_empty() {
            return None;
        }
        let modifiers = held.parse().ok()?;
        Some(Combo { modifiers, key })
    }
}

impl fmt::Display for Combo<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.modifiers.is_empty() {
            return f.write_str(self.key);
        }
        write!(f, "{}{COMBO_SEPARATOR}{}", self.modifiers, self.key)
    }
}

struct LabelledChord {
    held: Modifiers,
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
        if key.is_empty() || key.starts_with(SWITCH) {
            return None;
        }
        let modmask = bind.get("modmask").and_then(Value::as_i64).unwrap_or(0);
        Some(KeyCombo::pressed(Modifiers::of_mask(modmask), &key))
    }

    #[must_use]
    pub(crate) fn from_config(config: &str) -> Option<KeyCombo> {
        let combo = Combo::parsed(config)?;
        if [SWITCH, GESTURE].iter().any(|p| combo.key.starts_with(p)) {
            return None;
        }
        Some(KeyCombo::pressed(combo.modifiers, combo.key))
    }

    fn pressed(modifiers: Modifiers, key: &str) -> KeyCombo {
        let lowered_key = lower(key);
        let chord = LABELLED_CHORDS
            .iter()
            .find(|c| c.key == lowered_key && modifiers.contains_all(c.held));
        let (pressed, shown_key) = match chord {
            Some(chord) => (modifiers.without(chord.held), chord.label.to_string()),
            None => (modifiers, key_name(key)),
        };
        let config = Combo {
            modifiers,
            key: &lowered_key,
        };
        KeyCombo {
            config: config.to_string(),
            modifiers: pressed.caps(),
            key: shown_key,
        }
    }

    #[must_use]
    pub(crate) fn shown(&self) -> String {
        let mut caps = self.modifiers.clone();
        caps.push(self.key.clone());
        caps.join(COMBO_SEPARATOR)
    }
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
            capitalize(&rest)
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
        assert_eq!(combo(0, "XF86AudioRecord", 0).key, "Audio Record");
    }

    #[test]
    fn a_config_name_gives_the_caps_its_live_bind_gives() {
        let pairs = [
            ("SUPER+SHIFT+code:10", combo(65, "", 10)),
            ("SUPER+SHIFT+code:201", combo(65, "", 201)),
            ("SUPER+ALT+SHIFT+code:201", combo(73, "", 201)),
            (
                "SUPER+CTRL+xf86touchpadtoggle",
                combo(68, "XF86TouchpadToggle", 0),
            ),
            ("SUPER+q", combo(64, "Q", 0)),
            ("SUPER+CTRL+print", combo(68, "PRINT", 0)),
            ("xf86audioplay", combo(0, "XF86AudioPlay", 0)),
            ("xf86touchpadoff", combo(0, "XF86TouchpadOff", 0)),
            ("SUPER+mouse:272", combo(64, "mouse:272", 0)),
        ];
        for (config, live) in pairs {
            assert_eq!(KeyCombo::from_config(config), Some(live), "{config}");
        }
    }

    #[test]
    fn a_config_name_is_put_in_canonical_order() {
        let combo = KeyCombo::from_config("CTRL+SUPER+Q").expect("a combo");
        assert_eq!(combo.config, "SUPER+CTRL+q");
        assert_eq!(combo.shown(), "Super+Ctrl+Q");
        assert_eq!(
            KeyCombo::from_config("xf86audioplay").map(|c| c.shown()),
            Some("Play".into())
        );
        assert_eq!(
            KeyCombo::from_config("SUPER+code:19").map(|c| c.key),
            Some("0".into())
        );
    }

    #[test]
    fn a_config_name_without_a_key_is_none() {
        for config in [
            "",
            "SUPER+",
            "HYPER+q",
            "SUPER+gesture:3:up",
            "switch:on:Lid",
        ] {
            assert!(KeyCombo::from_config(config).is_none(), "{config}");
        }
    }

    #[test]
    fn a_combo_reads_its_modifiers_in_any_order_and_writes_them_in_one() {
        let combo = Combo::parsed("shift+SUPER+code:10").expect("a combo");
        assert_eq!(
            combo.modifiers,
            Modifiers::of(&[Modifier::Super, Modifier::Shift])
        );
        assert_eq!(combo.key, "code:10");
        assert_eq!(combo.to_string(), "SUPER+SHIFT+code:10");
        assert_eq!(
            Combo::parsed("print").map(|c| c.to_string()),
            Some("print".into())
        );
        assert!(Combo::parsed("HYPER+q").is_none());
        assert!(Combo::parsed("SUPER+").is_none());
        assert_eq!(
            "CTRL+ALT".parse::<Modifiers>().unwrap().caps(),
            vec!["Ctrl", "Alt"]
        );
    }

    #[test]
    fn releases_and_switches_are_not_keys() {
        assert!(KeyCombo::of(&json!({"key": "F24", "release": true})).is_none());
        assert!(KeyCombo::of(&json!({"key": "switch:on:Lid Switch"})).is_none());
    }
}
