use std::collections::BTreeMap;

use super::identity::ScreenId;
use super::layout::Layout;
use super::rules::{MonitorRule, Purpose, rules_for};

const ON: &str = "on";
const OFF: &str = "off";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SmoothAtLogin {
    login: String,
    in_effect: BTreeMap<ScreenId, bool>,
}

fn rules_by_screen(layout: &Layout, purpose: Purpose) -> BTreeMap<ScreenId, MonitorRule> {
    let rules = rules_for(layout, purpose).monitors;
    layout
        .screens
        .iter()
        .filter_map(|(id, screen)| {
            let rule = rules.iter().find(|rule| rule.output == screen.connector)?;
            Some((id.clone(), rule.clone()))
        })
        .collect()
}

impl SmoothAtLogin {
    #[must_use]
    pub(super) fn read(text: &str, login: &str) -> SmoothAtLogin {
        let mut lines = text.lines();
        if lines.next() != Some(login) {
            return SmoothAtLogin {
                login: login.into(),
                in_effect: BTreeMap::new(),
            };
        }
        let in_effect = lines
            .filter_map(|line| {
                let (on, id) = line.split_once('\t')?;
                Some((ScreenId(id.into()), on == ON))
            })
            .collect();
        SmoothAtLogin {
            login: login.into(),
            in_effect,
        }
    }

    #[must_use]
    pub(super) fn text(&self) -> String {
        let lines: Vec<String> = self
            .in_effect
            .iter()
            .map(|(id, on)| format!("{}\t{id}\n", if *on { ON } else { OFF }))
            .collect();
        format!("{}\n{}", self.login, lines.concat())
    }

    pub(super) fn applied(&mut self, before: &Layout, after: &Layout, purpose: Purpose) {
        let before_rules = rules_by_screen(before, purpose);
        for (id, rule) in rules_by_screen(after, purpose) {
            let Some(earlier) = before_rules.get(&id) else {
                self.in_effect.remove(&id);
                continue;
            };
            if !rule.shows_a_picture() || rule.differs_beyond_vrr(earlier) {
                self.in_effect.remove(&id);
                continue;
            }
            let (Some(was), Some(now)) = (before.screens.get(&id), after.screens.get(&id)) else {
                continue;
            };
            let in_effect = *self.in_effect.entry(id.clone()).or_insert(was.smooth);
            if in_effect == now.smooth {
                self.in_effect.remove(&id);
            }
        }
    }

    #[must_use]
    pub(super) fn waits_for_login(&self, id: &ScreenId) -> bool {
        self.in_effect.contains_key(id)
    }
}
