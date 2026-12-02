use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use super::fit::Fit;
use crate::hub::Hub;
use crate::modules::theme::SCHEMES_TOPIC;

#[derive(Debug, Default)]
pub(super) struct SchemeCollections(BTreeMap<String, Vec<String>>);

#[derive(Default, Deserialize)]
struct Listing {
    #[serde(default)]
    schemes: Vec<ListedScheme>,
}

#[derive(Deserialize)]
struct ListedScheme {
    id: String,
    wallpapers: Vec<String>,
}

impl SchemeCollections {
    #[must_use]
    pub(super) fn published(hub: &Hub) -> SchemeCollections {
        hub.get(SCHEMES_TOPIC)
            .map(SchemeCollections::from_listing)
            .unwrap_or_default()
    }

    #[must_use]
    pub(super) fn from_listing(listing: Value) -> SchemeCollections {
        let listing: Listing = serde_json::from_value(listing).unwrap_or_else(|error| {
            log::warn!("{SCHEMES_TOPIC}: {error}");
            Listing::default()
        });
        SchemeCollections(
            listing
                .schemes
                .into_iter()
                .map(|scheme| (scheme.id, scheme.wallpapers))
                .collect(),
        )
    }

    #[must_use]
    pub(super) fn of_scheme(&self, scheme: &str) -> Option<&[String]> {
        self.0.get(scheme).map(Vec::as_slice)
    }

    #[must_use]
    pub(super) fn schemes_made_for(&self, origin: &str) -> Vec<&str> {
        self.0
            .iter()
            .filter(|(_, collections)| Fit::of(origin, collections) == Fit::MadeForScheme)
            .map(|(scheme, _)| scheme.as_str())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_names_every_scheme_whose_collections_hold_it() {
        let collections = SchemeCollections(BTreeMap::from([
            (
                "dracula".to_string(),
                vec!["dharmx/walls/outrun".to_string()],
            ),
            (
                "nord".to_string(),
                vec!["theistic/nordic-wallpapers".to_string()],
            ),
            (
                "nord-light".to_string(),
                vec!["theistic/nordic-wallpapers".to_string()],
            ),
        ]));
        assert_eq!(
            collections.schemes_made_for("theistic/nordic-wallpapers/a.png"),
            ["nord", "nord-light"]
        );
        assert_eq!(
            collections.schemes_made_for("dharmx/walls/outrun/city.png"),
            ["dracula"]
        );
        assert!(
            collections
                .schemes_made_for("dharmx/walls/abstract/a.png")
                .is_empty()
        );
    }
}
