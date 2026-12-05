use std::ops::RangeInclusive;

use xkbcommon::xkb;

use super::LayoutNames;

const MATCHED_LAYOUT: xkb::LayoutIndex = 0;
const UNMODIFIED_LEVEL: xkb::LevelIndex = 0;
const POSITIONAL_KEYCODES: RangeInclusive<u32> = 10..=19;
const KEYCODE_PREFIX: &str = "code:";
const UNNAMED_KEYSYM_PREFIX: &str = "0x";
const VENDOR_KEYSYM_PREFIX: &str = "XF86";
const NUL: char = '\0';
const BARE_KEYSYMS: [xkb::Keysym; 3] = [
    xkb::Keysym::Print,
    xkb::Keysym::Pause,
    xkb::Keysym::Scroll_Lock,
];

pub(super) struct Keymap {
    keymap: xkb::Keymap,
}

impl Keymap {
    #[must_use]
    pub(super) fn of(names: &LayoutNames) -> Option<Keymap> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &context,
            names.rules.as_str(),
            names.model.as_str(),
            names.layout.as_str(),
            names.variant.as_str(),
            Some(names.options.clone()),
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )?;
        Some(Keymap { keymap })
    }

    #[must_use]
    pub(super) fn name_of(&self, keycode: u32) -> String {
        if POSITIONAL_KEYCODES.contains(&keycode) {
            return positional_name(keycode);
        }
        self.symbol(keycode)
            .and_then(named)
            .unwrap_or_else(|| positional_name(keycode))
    }

    #[must_use]
    pub(super) fn keycodes_of(&self, key: &str) -> Vec<u32> {
        if let Some(code) = key.strip_prefix(KEYCODE_PREFIX) {
            return code.parse().into_iter().collect();
        }
        if key.contains(NUL) {
            return Vec::new();
        }
        let wanted = xkb::keysym_from_name(key, xkb::KEYSYM_CASE_INSENSITIVE);
        if wanted == xkb::Keysym::NoSymbol {
            return Vec::new();
        }
        self.keycodes()
            .filter(|keycode| self.symbol(*keycode) == Some(wanted))
            .collect()
    }

    #[must_use]
    pub(super) fn stands_alone(&self, keycode: u32) -> bool {
        self.symbol(keycode).is_some_and(|symbol| {
            symbol.is_function_key()
                || BARE_KEYSYMS.contains(&symbol)
                || xkb::keysym_get_name(symbol).starts_with(VENDOR_KEYSYM_PREFIX)
        })
    }

    fn keycodes(&self) -> RangeInclusive<u32> {
        self.keymap.min_keycode().raw()..=self.keymap.max_keycode().raw()
    }

    fn symbol(&self, keycode: u32) -> Option<xkb::Keysym> {
        self.keymap
            .key_get_syms_by_level(xkb::Keycode::new(keycode), MATCHED_LAYOUT, UNMODIFIED_LEVEL)
            .first()
            .copied()
            .filter(|symbol| *symbol != xkb::Keysym::NoSymbol)
    }
}

fn positional_name(keycode: u32) -> String {
    format!("{KEYCODE_PREFIX}{keycode}")
}

fn named(symbol: xkb::Keysym) -> Option<String> {
    let name = xkb::keysym_get_name(symbol);
    if name.is_empty() || name.starts_with(UNNAMED_KEYSYM_PREFIX) {
        return None;
    }
    Some(name.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: u32 = 24;
    const Y_ON_US: u32 = 29;
    const A_ON_US: u32 = 38;
    const ONE: u32 = 10;
    const OPEN_BRACKET_ON_US: u32 = 34;
    const SLASH_ON_US: u32 = 61;
    const F5: u32 = 71;
    const PRINT: u32 = 107;
    const AUDIO_PLAY: u32 = 172;
    const RETURN: u32 = 36;

    fn keymap(layout: &str) -> Keymap {
        Keymap::of(&LayoutNames {
            rules: "evdev".into(),
            model: "pc105".into(),
            layout: layout.into(),
            variant: String::new(),
            options: String::new(),
        })
        .expect("xkeyboard-config has this layout")
    }

    #[test]
    fn keys_are_named_by_their_unshifted_symbol_and_the_digit_row_by_position() {
        let us = keymap("us");
        assert_eq!(us.name_of(Q), "q");
        assert_eq!(us.name_of(SLASH_ON_US), "slash");
        assert_eq!(us.name_of(RETURN), "return");
        assert_eq!(us.name_of(AUDIO_PLAY), "xf86audioplay");
        assert_eq!(us.name_of(ONE), "code:10");
    }

    #[test]
    fn another_layout_names_keys_by_its_own_symbols() {
        let de = keymap("de");
        assert_eq!(de.name_of(OPEN_BRACKET_ON_US), "udiaeresis");
        assert_eq!(de.name_of(Y_ON_US), "z");
        assert_eq!(de.keycodes_of("udiaeresis"), vec![OPEN_BRACKET_ON_US]);
        let fr = keymap("fr");
        assert_eq!(fr.name_of(ONE), "code:10");
        assert_eq!(fr.name_of(Q), "a");
    }

    #[test]
    fn a_key_spelled_by_symbol_or_code_finds_its_keycode() {
        let us = keymap("us");
        assert_eq!(us.keycodes_of("slash"), vec![SLASH_ON_US]);
        assert_eq!(us.keycodes_of("SLASH"), vec![SLASH_ON_US]);
        assert_eq!(us.keycodes_of("code:61"), vec![SLASH_ON_US]);
        assert!(us.keycodes_of("mouse:272").is_empty());
        assert!(us.keycodes_of("no_such_key").is_empty());
    }

    #[test]
    fn only_function_print_and_vendor_keys_stand_alone() {
        let us = keymap("us");
        assert!(us.stands_alone(F5));
        assert!(us.stands_alone(PRINT));
        assert!(us.stands_alone(AUDIO_PLAY));
        assert!(!us.stands_alone(A_ON_US));
        assert!(!us.stands_alone(RETURN));
    }
}
