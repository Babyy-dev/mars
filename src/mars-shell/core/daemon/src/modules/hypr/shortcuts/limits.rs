use crate::modules::hypr::key_combo::{COMBO_SEPARATOR, Combo, Modifiers};

pub(super) const MOST_KEYS: usize = 32;
pub(super) const MOST_ADDED: usize = 200;
pub(super) const LONGEST_NAME_BYTES: usize = 200;
pub(super) const LONGEST_RUN_BYTES: usize = 4096;
const LONGEST_COMBO_BYTES: usize = 100;
const LONGEST_ID_BYTES: usize = 100;
const LONGEST_MODIFIERS_BYTES: usize = 40;
const LUA_MODIFIER_WORDS: [&str; 9] = [
    "SUPER", "WIN", "LOGO", "MOD4", "CTRL", "CONTROL", "ALT", "MOD1", "SHIFT",
];

#[must_use]
pub(super) fn is_combo(text: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '+');
    let every_part_named = text.split(COMBO_SEPARATOR).all(|part| !part.is_empty());
    if text.len() > LONGEST_COMBO_BYTES || !text.chars().all(allowed) || !every_part_named {
        return false;
    }
    Combo::parsed(text).is_some_and(|combo| {
        !LUA_MODIFIER_WORDS
            .iter()
            .any(|word| word.eq_ignore_ascii_case(combo.key))
    })
}

#[must_use]
pub(super) fn are_combos(combos: &[String]) -> bool {
    combos.len() <= MOST_KEYS && combos.iter().all(|combo| is_combo(combo))
}

#[must_use]
pub(super) fn is_id(text: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-');
    !text.is_empty() && text.len() <= LONGEST_ID_BYTES && text.chars().all(allowed)
}

#[must_use]
pub(super) fn is_modifiers(text: &str) -> bool {
    text.len() <= LONGEST_MODIFIERS_BYTES
        && text
            .parse::<Modifiers>()
            .is_ok_and(|modifiers| !modifiers.is_empty())
}

#[must_use]
pub(super) fn is_name(text: &str) -> bool {
    !text.is_empty() && text.len() <= LONGEST_NAME_BYTES
}

#[must_use]
pub(super) fn is_run(line: &str) -> bool {
    !line.is_empty() && line.len() <= LONGEST_RUN_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos_are_what_the_lua_reader_takes() {
        for good in [
            "SUPER+q",
            "SUPER+SHIFT+code:10",
            "xf86audioplay",
            "CTRL+ALT+t",
        ] {
            assert!(is_combo(good), "{good}");
        }
        let long_key = format!("SUPER+{}", "a".repeat(LONGEST_COMBO_BYTES));
        for bad in [
            "",
            "SUPER+",
            "SUPER",
            "SUPER+win",
            "SUPER+q+w",
            "SUPER++q",
            "+q",
            "SUPER+a b",
            "SUPER+ä",
            "SUPER+(",
            "HYPER+q",
            long_key.as_str(),
        ] {
            assert!(!is_combo(bad), "{bad}");
        }
        let too_many: Vec<String> = (0..=MOST_KEYS).map(|_| "SUPER+q".to_string()).collect();
        assert!(!are_combos(&too_many));
        assert!(are_combos(&too_many[..MOST_KEYS]));
    }

    #[test]
    fn ids_modifiers_names_and_commands_have_the_lua_readers_limits() {
        assert!(is_id("workspace.go/1"));
        assert!(is_id("mine.12"));
        let long_id = "a".repeat(LONGEST_ID_BYTES + 1);
        for bad in ["", "a b", "a\"b", long_id.as_str()] {
            assert!(!is_id(bad), "{bad}");
        }
        assert!(is_modifiers("SUPER+ALT"));
        assert!(!is_modifiers(""));
        assert!(!is_modifiers("SUPER+q"));
        assert!(is_name(&"n".repeat(LONGEST_NAME_BYTES)));
        assert!(!is_name(&"n".repeat(LONGEST_NAME_BYTES + 1)));
        assert!(!is_name(""));
        assert!(is_run(&"r".repeat(LONGEST_RUN_BYTES)));
        assert!(!is_run(&"r".repeat(LONGEST_RUN_BYTES + 1)));
    }
}
