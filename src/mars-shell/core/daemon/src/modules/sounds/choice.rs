use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::catalog::{Catalog, FREEDESKTOP, Source};
use super::events::{ByDefault, EventId};
use crate::modules::clicks::Cuts;
use crate::modules::theme::settings_file::SoundsSetting;

pub(super) const NONE: &str = "none";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    Theme(String),
    Silent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Choice {
    pub theme: String,
    pub picks: BTreeMap<EventId, Pick>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Chosen {
    pub theme: String,
    pub source: Source,
    pub variants: Option<Cuts<Source>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Effective(pub BTreeMap<EventId, Chosen>);

impl Pick {
    #[must_use]
    pub(super) fn from_word(word: &str) -> Pick {
        if word == NONE {
            Pick::Silent
        } else {
            Pick::Theme(word.to_string())
        }
    }

    #[must_use]
    pub(super) fn as_word(&self) -> &str {
        match self {
            Pick::Theme(theme) => theme,
            Pick::Silent => NONE,
        }
    }
}

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            theme: FREEDESKTOP.into(),
            picks: BTreeMap::new(),
        }
    }
}

impl Choice {
    #[must_use]
    pub(super) fn from_setting(setting: &SoundsSetting) -> Choice {
        let picks = setting
            .picks
            .iter()
            .filter_map(|(event, word)| Some((EventId::known(event)?, Pick::from_word(word))))
            .collect();
        Choice {
            theme: setting.theme.clone().unwrap_or_else(|| FREEDESKTOP.into()),
            picks,
        }
    }

    #[must_use]
    pub(super) fn with_theme(&self, theme: &str) -> Choice {
        let chosen = Pick::Theme(theme.to_string());
        let picks = self
            .picks
            .iter()
            .filter(|(event, pick)| event.by_default() == ByDefault::Silent || **pick != chosen)
            .map(|(event, pick)| (*event, pick.clone()))
            .collect();
        Choice {
            theme: theme.to_string(),
            picks,
        }
    }

    #[must_use]
    pub(super) fn with_pick(&self, event: EventId, pick: Option<Pick>) -> Choice {
        let mut changed = self.clone();
        match pick {
            Some(pick) => changed.picks.insert(event, pick),
            None => changed.picks.remove(&event),
        };
        changed
    }

    #[must_use]
    pub(super) fn effective(&self, catalog: &Catalog) -> Effective {
        let chosen = EventId::all()
            .filter_map(|event| Some((event, self.chosen_for(event, catalog)?)))
            .collect();
        Effective(chosen)
    }

    fn chosen_for(&self, event: EventId, catalog: &Catalog) -> Option<Chosen> {
        let picked = match self.picks.get(&event) {
            Some(Pick::Silent) => return None,
            Some(Pick::Theme(theme)) => Some(theme.as_str()),
            None if event.by_default() == ByDefault::Silent => return None,
            None => None,
        };
        let candidates = picked.into_iter().chain([self.theme.as_str(), FREEDESKTOP]);
        for theme in candidates {
            if let Some(source) = catalog.source(theme, event) {
                return Some(Chosen {
                    theme: theme.to_string(),
                    source,
                    variants: catalog.variants(theme, event),
                });
            }
        }
        None
    }

    #[must_use]
    pub(super) fn defaults(&self, catalog: &Catalog) -> Effective {
        let unpicked = Choice {
            theme: self.theme.clone(),
            picks: BTreeMap::new(),
        };
        unpicked.effective(catalog)
    }

    #[must_use]
    pub(super) fn picks_json(&self) -> Value {
        let picks: Map<String, Value> = self
            .picks
            .iter()
            .map(|(event, pick)| (event.to_string(), json!(pick.as_word())))
            .collect();
        Value::Object(picks)
    }
}

impl Effective {
    #[must_use]
    pub(super) fn as_json(&self) -> Value {
        let effective: Map<String, Value> = EventId::all()
            .map(|event| {
                let theme = self.0.get(&event).map_or(NONE, |chosen| &chosen.theme);
                (event.to_string(), json!(theme))
            })
            .collect();
        Value::Object(effective)
    }
}
