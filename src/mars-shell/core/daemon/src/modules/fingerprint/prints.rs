use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde_json::{Value, json};

use crate::mailbox::CmdError;

const SLOTS: [&str; 10] = [
    "left-thumb",
    "left-index-finger",
    "left-middle-finger",
    "left-ring-finger",
    "left-little-finger",
    "right-thumb",
    "right-index-finger",
    "right-middle-finger",
    "right-ring-finger",
    "right-little-finger",
];
const SUGGESTIONS: [&str; 10] = [
    "Right thumb",
    "Right index",
    "Right middle",
    "Right ring",
    "Right little",
    "Left thumb",
    "Left index",
    "Left middle",
    "Left ring",
    "Left little",
];
pub(super) const MOST: usize = SLOTS.len();
const NAME_MOST_CHARACTERS: usize = 40;
pub(super) const FULL: &str = "10 is the most. Remove one to add another.";
const TOO_LONG: &str = "A name is at most 40 characters";
const UNSHOWABLE: &str = "A name can't hold control or text-direction characters";
const TEXT_DIRECTION_EMBEDDINGS: RangeInclusive<char> = '\u{202a}'..='\u{202e}';
const TEXT_DIRECTION_ISOLATES: RangeInclusive<char> = '\u{2066}'..='\u{2069}';
const TAKEN: &str = "Another fingerprint is called that";
const EXISTS: &str = "exists";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Slot(usize);

impl Slot {
    #[must_use]
    pub(super) fn named(name: &str) -> Option<Slot> {
        SLOTS.iter().position(|slot| *slot == name).map(Slot)
    }

    #[must_use]
    pub(super) fn name(self) -> &'static str {
        SLOTS[self.0]
    }

    fn every() -> impl Iterator<Item = Slot> {
        (0..SLOTS.len()).map(Slot)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Prints {
    enrolled: Vec<Slot>,
    names: BTreeMap<String, String>,
}

impl Prints {
    #[must_use]
    pub(super) fn new(listed: &[String], names: BTreeMap<String, String>) -> Prints {
        let enrolled = Slot::every()
            .filter(|slot| listed.iter().any(|name| name == slot.name()))
            .collect();
        Prints { enrolled, names }
    }

    #[must_use]
    pub(super) fn slots(&self) -> &[Slot] {
        &self.enrolled
    }

    #[must_use]
    pub(super) fn len(&self) -> usize {
        self.enrolled.len()
    }

    #[must_use]
    pub(super) fn holds(&self, slot: Slot) -> bool {
        self.enrolled.contains(&slot)
    }

    #[must_use]
    pub(super) fn first_free(&self) -> Option<Slot> {
        Slot::every().find(|slot| !self.holds(*slot))
    }

    #[must_use]
    pub(super) fn default_name(&self, slot: Slot) -> String {
        let mut taken: Vec<String> = self
            .enrolled
            .iter()
            .filter(|other| **other != slot)
            .filter_map(|other| self.names.get(other.name()))
            .map(|name| name.to_lowercase())
            .collect();
        Slot::every()
            .filter(|other| {
                *other == slot || (self.holds(*other) && !self.names.contains_key(other.name()))
            })
            .find_map(|other| {
                let name = default_names()
                    .find(|name| !taken.contains(&name.to_lowercase()))
                    .expect("an endless run of default names has one no other print shows");
                if other == slot {
                    return Some(name);
                }
                taken.push(name.to_lowercase());
                None
            })
            .expect("the slot asked about is one of the unnamed slots walked")
    }

    #[must_use]
    pub(super) fn shown_name(&self, slot: Slot) -> String {
        self.names
            .get(slot.name())
            .cloned()
            .unwrap_or_else(|| self.default_name(slot))
    }

    #[must_use]
    pub(super) fn to_json(&self) -> Value {
        let rows: Vec<Value> = self
            .enrolled
            .iter()
            .map(|slot| {
                json!({
                    "slot": slot.name(),
                    "name": self.shown_name(*slot),
                    "named": self.names.contains_key(slot.name()),
                })
            })
            .collect();
        Value::Array(rows)
    }

    #[must_use]
    pub(super) fn suggestions(&self) -> Vec<&'static str> {
        let in_use: Vec<String> = self
            .enrolled
            .iter()
            .map(|slot| self.shown_name(*slot).to_lowercase())
            .collect();
        SUGGESTIONS
            .into_iter()
            .filter(|suggestion| !in_use.contains(&suggestion.to_lowercase()))
            .collect()
    }

    pub(super) fn checked_name(&self, slot: Slot, typed: &str) -> Result<Option<String>, CmdError> {
        if !self.holds(slot) {
            return Err(CmdError::not_found(format!(
                "no fingerprint in {}",
                slot.name()
            )));
        }
        let name = typed.trim();
        if name.is_empty() {
            return Ok(None);
        }
        if name.chars().count() > NAME_MOST_CHARACTERS {
            return Err(CmdError::bad_request(TOO_LONG.into()));
        }
        if name.chars().any(is_unshowable) {
            return Err(CmdError::bad_request(UNSHOWABLE.into()));
        }
        let wanted = name.to_lowercase();
        let taken = self
            .enrolled
            .iter()
            .filter(|other| **other != slot)
            .any(|other| self.shown_name(*other).to_lowercase() == wanted);
        if taken {
            return Err(CmdError::new(EXISTS, TAKEN.into()));
        }
        Ok(Some(name.to_string()))
    }

    #[must_use]
    pub(super) fn with_name(&self, slot: Slot, name: Option<String>) -> Prints {
        let mut named = self.clone();
        match name {
            Some(name) => named.names.insert(slot.name().to_string(), name),
            None => named.names.remove(slot.name()),
        };
        named
    }

    #[must_use]
    pub(super) fn with_enrolled(&self, slot: Slot) -> Prints {
        let mut grown = self.clone();
        if !grown.holds(slot) {
            grown.enrolled.push(slot);
            grown.enrolled.sort();
        }
        grown
    }

    #[must_use]
    pub(super) fn without(&self, gone: &[Slot]) -> Prints {
        let kept = |slot: &Slot| !gone.contains(slot);
        Prints {
            enrolled: self.enrolled.iter().copied().filter(kept).collect(),
            names: self
                .names
                .iter()
                .filter(|(slot, _)| Slot::named(slot).is_none_or(|slot| kept(&slot)))
                .map(|(slot, name)| (slot.clone(), name.clone()))
                .collect(),
        }
    }

    #[must_use]
    pub(super) fn names_a_gone_print(&self) -> bool {
        self.names
            .keys()
            .any(|slot| Slot::named(slot).is_none_or(|slot| !self.holds(slot)))
    }

    #[must_use]
    pub(super) fn with_names_of_enrolled_only(&self) -> Prints {
        Prints {
            enrolled: self.enrolled.clone(),
            names: self.stored_names().into_iter().collect(),
        }
    }

    #[must_use]
    pub(super) fn stored_names(&self) -> Vec<(String, String)> {
        self.enrolled
            .iter()
            .filter_map(|slot| {
                let name = self.names.get(slot.name())?;
                Some((slot.name().to_string(), name.clone()))
            })
            .collect()
    }
}

fn default_names() -> impl Iterator<Item = String> {
    (1..).map(|number: usize| format!("Fingerprint {number}"))
}

fn is_unshowable(character: char) -> bool {
    character.is_control()
        || TEXT_DIRECTION_EMBEDDINGS.contains(&character)
        || TEXT_DIRECTION_ISOLATES.contains(&character)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(slots: &[&str]) -> Vec<String> {
        slots.iter().map(|slot| (*slot).to_string()).collect()
    }

    fn names(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(slot, name)| ((*slot).to_string(), (*name).to_string()))
            .collect()
    }

    #[test]
    fn prints_come_in_fprintds_slot_order_whatever_order_it_lists_them() {
        let prints = Prints::new(
            &listed(&["right-thumb", "left-index-finger", "a-toe"]),
            BTreeMap::new(),
        );
        let slots: Vec<&str> = prints.slots().iter().map(|slot| slot.name()).collect();
        assert_eq!(slots, vec!["left-index-finger", "right-thumb"]);
    }

    #[test]
    fn the_default_name_is_the_smallest_number_no_other_print_shows() {
        let prints = Prints::new(&listed(&["left-middle-finger"]), BTreeMap::new());
        assert_eq!(
            prints.to_json(),
            json!([{"slot": "left-middle-finger", "name": "Fingerprint 1", "named": false}])
        );
        let right_little = Slot::named("right-little-finger").unwrap();
        assert_eq!(prints.default_name(right_little), "Fingerprint 2");
        let gap = Prints::new(
            &listed(&["left-thumb", "left-index-finger", "left-middle-finger"]),
            names(&[
                ("left-thumb", "Fingerprint 1"),
                ("left-index-finger", "fingerprint 2"),
                ("left-middle-finger", "Office"),
            ]),
        );
        let ring = Slot::named("left-ring-finger").unwrap();
        assert_eq!(gap.default_name(ring), "Fingerprint 3");
    }

    #[test]
    fn unnamed_prints_take_free_numbers_in_slot_order() {
        let prints = Prints::new(
            &listed(&["left-little-finger", "left-index-finger", "left-thumb"]),
            names(&[
                ("left-thumb", "fingerprint 2"),
                ("left-ring-finger", "Fingerprint 1"),
            ]),
        );
        let index = Slot::named("left-index-finger").unwrap();
        let little = Slot::named("left-little-finger").unwrap();
        assert_eq!(prints.shown_name(index), "Fingerprint 1");
        assert_eq!(prints.shown_name(little), "Fingerprint 3");
        let thumb = Slot::named("left-thumb").unwrap();
        let unnamed_thumb = prints.with_name(thumb, None);
        assert_eq!(unnamed_thumb.shown_name(thumb), "Fingerprint 1");
        assert_eq!(unnamed_thumb.shown_name(index), "Fingerprint 2");
        assert_eq!(unnamed_thumb.shown_name(little), "Fingerprint 3");
        assert_eq!(
            unnamed_thumb.to_json(),
            Prints::new(
                &listed(&["left-thumb", "left-little-finger", "left-index-finger"]),
                BTreeMap::new()
            )
            .to_json()
        );
    }

    #[test]
    fn adding_takes_the_first_free_slot() {
        let prints = Prints::new(
            &listed(&["left-thumb", "left-middle-finger"]),
            BTreeMap::new(),
        );
        assert_eq!(prints.first_free(), Slot::named("left-index-finger"));
        let every: Vec<String> = SLOTS.iter().map(|slot| (*slot).to_string()).collect();
        let full = Prints::new(&every, BTreeMap::new());
        assert_eq!(full.len(), MOST);
        assert_eq!(full.first_free(), None);
    }

    #[test]
    fn a_name_is_trimmed_and_an_empty_one_drops_the_stored_name() {
        let prints = Prints::new(&listed(&["left-thumb"]), BTreeMap::new());
        let thumb = Slot::named("left-thumb").unwrap();
        assert_eq!(
            prints.checked_name(thumb, "  Work  ").unwrap(),
            Some("Work".to_string())
        );
        assert_eq!(prints.checked_name(thumb, "   ").unwrap(), None);
    }

    #[test]
    fn a_name_with_control_or_text_direction_characters_is_refused() {
        let prints = Prints::new(&listed(&["left-thumb"]), BTreeMap::new());
        let thumb = Slot::named("left-thumb").unwrap();
        for typed in [
            "Desk\nHome",
            "Desk\u{7}",
            "Desk\u{9b}",
            "\u{202e}kseD",
            "Desk\u{202a}",
            "\u{2066}Desk\u{2069}",
            "Desk\u{2068}",
        ] {
            let refused = prints.checked_name(thumb, typed).unwrap_err();
            assert_eq!(refused.code, "bad_request", "{typed:?}");
            assert_eq!(refused.msg, UNSHOWABLE, "{typed:?}");
        }
        assert!(prints.checked_name(thumb, "Desk \u{2014} Home").is_ok());
        assert!(prints.checked_name(thumb, "\u{5d1}\u{5d9}\u{5ea}").is_ok());
    }

    #[test]
    fn a_name_past_forty_characters_is_refused() {
        let prints = Prints::new(&listed(&["left-thumb"]), BTreeMap::new());
        let thumb = Slot::named("left-thumb").unwrap();
        assert!(prints.checked_name(thumb, &"é".repeat(40)).is_ok());
        let refused = prints.checked_name(thumb, &"é".repeat(41)).unwrap_err();
        assert_eq!(refused.code, "bad_request");
        assert_eq!(refused.msg, TOO_LONG);
    }

    #[test]
    fn another_prints_shown_name_in_any_case_is_taken() {
        let prints = Prints::new(
            &listed(&["left-thumb", "left-index-finger"]),
            names(&[("left-thumb", "Right Thumb")]),
        );
        let index = Slot::named("left-index-finger").unwrap();
        let thumb = Slot::named("left-thumb").unwrap();
        assert_eq!(
            prints.checked_name(index, "right thumb").unwrap_err().code,
            "exists"
        );
        assert_eq!(
            prints.checked_name(thumb, "fingerprint 1").unwrap_err().msg,
            TAKEN
        );
        assert!(prints.checked_name(thumb, "RIGHT THUMB").is_ok());
    }

    #[test]
    fn naming_a_slot_with_no_print_is_not_found() {
        let prints = Prints::new(&listed(&["left-thumb"]), BTreeMap::new());
        let ring = Slot::named("left-ring-finger").unwrap();
        assert_eq!(
            prints.checked_name(ring, "Ring").unwrap_err().code,
            "not_found"
        );
    }

    #[test]
    fn suggestions_leave_out_names_in_use_in_any_case() {
        let prints = Prints::new(
            &listed(&["left-thumb", "right-thumb"]),
            names(&[("left-thumb", "right THUMB"), ("right-thumb", "Mine")]),
        );
        let suggestions = prints.suggestions();
        assert!(!suggestions.contains(&"Right thumb"));
        assert_eq!(suggestions.first(), Some(&"Right index"));
        assert_eq!(suggestions.len(), 9);
    }

    #[test]
    fn a_stored_name_for_a_slot_fprintd_doesnt_list_is_dropped_at_the_next_write() {
        let prints = Prints::new(
            &listed(&["left-thumb"]),
            names(&[("left-thumb", "Work"), ("right-thumb", "Gone")]),
        );
        assert_eq!(
            prints.stored_names(),
            vec![("left-thumb".to_string(), "Work".to_string())]
        );
        let thumb = Slot::named("left-thumb").unwrap();
        assert!(prints.without(&[thumb]).stored_names().is_empty());
        let enrolled_again = prints.without(&[thumb]).with_enrolled(thumb);
        assert_eq!(enrolled_again.shown_name(thumb), "Fingerprint 1");
        let renamed = prints.with_name(thumb, None);
        assert!(renamed.stored_names().is_empty());
    }
}
