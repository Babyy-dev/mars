use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use super::mime_apps_list::{Group, MimeAppsList};
use super::search_path::Level;
use crate::modules::files::mime::MimeDb;
use crate::util::desktop::{AppIndex, Entry};

const FILE_FIELD_CODES: [char; 4] = ['f', 'F', 'u', 'U'];

#[derive(Debug, Default, PartialEq)]
pub(super) struct Choices {
    pub default: Option<String>,
    pub recommended: Vec<String>,
    pub related: Vec<String>,
    pub named: HashSet<String>,
}

pub(super) struct LevelLists {
    lists: Vec<MimeAppsList>,
    data_dir: Option<PathBuf>,
}

pub(super) fn read_levels(levels: Vec<Level>) -> io::Result<Vec<LevelLists>> {
    levels
        .into_iter()
        .map(|level| {
            let mut lists = Vec::new();
            for path in &level.lists {
                if let Some(list) = MimeAppsList::read(path).map_err(|error| {
                    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
                })? {
                    lists.push(list);
                }
            }
            Ok(LevelLists {
                lists,
                data_dir: level.data_dir,
            })
        })
        .collect()
}

pub(super) struct Associations<'read> {
    pub levels: &'read [LevelLists],
    pub apps: &'read AppIndex,
    pub types: &'read MimeDb,
}

impl Associations<'_> {
    #[must_use]
    pub(super) fn choices(&self, mime: &str) -> Choices {
        let mut blocked = HashSet::new();
        let mut choices = Choices::default();
        for (at, mime) in self.types.lineage(mime).into_iter().enumerate() {
            let named_defaults = self.listed(Group::Defaults, mime);
            let associated = self.associated(mime, &mut blocked);
            if choices.default.is_none() {
                choices.default = named_defaults
                    .iter()
                    .chain(&associated)
                    .find(|id| self.apps.entry(id).is_some_and(takes_files))
                    .cloned();
            }
            choices.named.extend(named_defaults);
            choices.named.extend(self.listed(Group::Added, mime));
            if at == 0 {
                choices.recommended = associated;
                continue;
            }
            for id in associated {
                if !choices.recommended.contains(&id) && !choices.related.contains(&id) {
                    choices.related.push(id);
                }
            }
        }
        choices
    }

    fn is_type(&self, key: &str, mime: &str) -> bool {
        self.types.canonical(key) == mime
    }

    fn listed(&self, group: Group, mime: &str) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        let lists = self.levels.iter().flat_map(|level| &level.lists);
        for id in lists.flat_map(|list| list.ids(group, |key| self.is_type(key, mime))) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    fn associated(&self, mime: &str, blocked: &mut HashSet<String>) -> Vec<String> {
        let mut hits: Vec<String> = Vec::new();
        let mut take = |id: &str, blocked: &HashSet<String>| {
            if !blocked.contains(id) && !hits.iter().any(|hit| hit == id) {
                hits.push(id.to_string());
            }
        };
        for level in self.levels {
            for list in &level.lists {
                for id in list.ids(Group::Added, |key| self.is_type(key, mime)) {
                    take(&id, blocked);
                }
            }
            for list in &level.lists {
                blocked.extend(list.ids(Group::Removed, |key| self.is_type(key, mime)));
            }
            let Some(data_dir) = &level.data_dir else {
                continue;
            };
            for entry in self.declaring(data_dir, mime) {
                take(&entry.id, blocked);
            }
        }
        hits.retain(|id| self.apps.entry(id).is_some());
        hits
    }

    fn declaring(&self, data_dir: &Path, mime: &str) -> Vec<&Entry> {
        let mut declared: Vec<(&str, &Entry)> = self
            .apps
            .entries()
            .iter()
            .filter(|entry| entry.data_dir == data_dir)
            .flat_map(|entry| {
                entry
                    .mime_types
                    .iter()
                    .map(move |key| (key.as_str(), entry))
            })
            .filter(|(key, _)| self.is_type(key, mime))
            .collect();
        declared.sort_by_key(|(key, _)| *key);
        declared.into_iter().map(|(_, entry)| entry).collect()
    }
}

#[must_use]
pub(super) fn takes_files(entry: &Entry) -> bool {
    let mut chars = entry.exec.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            continue;
        }
        match chars.next() {
            Some(code) if FILE_FIELD_CODES.contains(&code) => return true,
            Some(_) | None => {}
        }
    }
    false
}
