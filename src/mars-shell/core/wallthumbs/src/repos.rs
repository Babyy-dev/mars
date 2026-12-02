use std::collections::{BTreeMap, BTreeSet};

use mars_wallpaper_collections::Collection;

pub(crate) struct Repos {
    by_name: BTreeMap<String, Vec<Collection>>,
}

impl Repos {
    #[must_use]
    pub(crate) fn of(names: &BTreeSet<String>) -> Repos {
        let mut by_name: BTreeMap<String, Vec<Collection>> = BTreeMap::new();
        for name in names {
            match name.parse::<Collection>() {
                Ok(collection) => by_name
                    .entry(collection.repo().to_owned())
                    .or_default()
                    .push(collection),
                Err(error) => log::warn!("skipped: {error}"),
            }
        }
        Repos { by_name }
    }

    #[must_use]
    pub(crate) fn contains(&self, repo: &str) -> bool {
        self.by_name.contains_key(repo)
    }

    pub(crate) fn by_repo(&self) -> impl Iterator<Item = (&str, &[Collection])> {
        self.by_name
            .iter()
            .map(|(repo, collections)| (repo.as_str(), collections.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collections_are_grouped_by_repo_and_malformed_names_skipped() {
        let names: BTreeSet<String> = ["alice/walls", "alice/walls/sky", "bob/art", "loose"]
            .into_iter()
            .map(String::from)
            .collect();
        let repos = Repos::of(&names);
        let grouped: Vec<(&str, usize)> = repos
            .by_repo()
            .map(|(repo, collections)| (repo, collections.len()))
            .collect();
        assert_eq!(grouped, [("alice/walls", 2), ("bob/art", 1)]);
        assert!(!repos.contains("loose"));
    }
}
