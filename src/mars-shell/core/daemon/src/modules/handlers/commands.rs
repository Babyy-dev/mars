use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use super::choices::{Associations, Choices, Lookup, takes_files};
use super::mime_apps_list::{Group, MimeAppsList};
use super::search_path::{LIST_NAME, SearchPath};
use crate::mailbox::CmdError;
use crate::modules::files::mime::MimeDb;
use crate::util::desktop::{AppIndex, Entry};

const RUNNABLE_TYPES: [&str; 2] = ["application/x-executable", "application/x-desktop"];

pub(super) struct Read {
    pub search: SearchPath,
    pub apps: Arc<AppIndex>,
    pub types: MimeDb,
    lookup: Lookup,
}

impl Read {
    pub(super) fn now(search: SearchPath, apps: Arc<AppIndex>, types: MimeDb) -> io::Result<Read> {
        let lookup = Lookup::read(search.levels(), &apps, &types)?;
        Ok(Read {
            search,
            apps,
            types,
            lookup,
        })
    }

    #[must_use]
    pub(super) fn choices(&self, mime: &str) -> Choices {
        self.associations().choices(mime)
    }

    #[must_use]
    pub(super) fn named_defaults(&self, mime: &str) -> Vec<String> {
        self.associations().named_defaults(mime)
    }

    #[must_use]
    pub(super) fn user_named_defaults(&self, mime: &str) -> &[String] {
        self.lookup.user_named_defaults(mime)
    }

    fn associations(&self) -> Associations<'_> {
        Associations {
            lookup: &self.lookup,
            apps: &self.apps,
            types: &self.types,
        }
    }

    #[must_use]
    pub(super) fn opening_choices(&self, mime: &str) -> (String, Choices) {
        if let Some(safe) = self.safe_type(mime) {
            return (safe.to_string(), self.choices(safe));
        }
        let mime = self.types.canonical(mime);
        let never_by_default = Choices {
            default: None,
            ..self.choices(mime)
        };
        (mime.to_string(), never_by_default)
    }

    fn safe_type<'read>(&'read self, mime: &'read str) -> Option<&'read str> {
        let lineage = self.types.lineage(mime);
        if !lineage.iter().any(|known| RUNNABLE_TYPES.contains(known)) {
            return lineage.first().copied();
        }
        lineage.into_iter().find(|known| known.starts_with("text/"))
    }

    pub(super) fn offered(&self, entry: &Entry, named: &HashSet<String>) -> bool {
        takes_files(entry)
            && (named.contains(&entry.id) || entry.should_show(&self.search.desktops))
    }

    fn apps_json(&self, ids: &[String], named: &HashSet<String>) -> Vec<Value> {
        ids.iter()
            .filter_map(|id| self.apps.entry(id))
            .filter(|entry| self.offered(entry, named))
            .map(app_json)
            .collect()
    }

    #[must_use]
    pub(super) fn list(&self, mime: &str) -> Value {
        let (mime, choices) = self.opening_choices(mime);
        let default = choices
            .default
            .as_deref()
            .and_then(|id| self.apps.entry(id))
            .map(app_json);
        json!({
            "mime": mime,
            "default": default,
            "recommended": self.apps_json(&choices.recommended, &choices.named),
            "related": self.apps_json(&choices.related, &choices.named),
            "apps_stamp": stamp_of(&self.all_apps()),
        })
    }

    #[must_use]
    pub(super) fn all(&self) -> Value {
        let apps = self.all_apps();
        json!({"stamp": stamp_of(&apps), "apps": apps})
    }

    fn all_apps(&self) -> Vec<Value> {
        let nobody_named = HashSet::new();
        let mut shown: Vec<&Entry> = self
            .apps
            .entries()
            .iter()
            .filter(|entry| self.offered(entry, &nobody_named))
            .collect();
        shown.sort_by_cached_key(|entry| entry.name.to_lowercase());
        shown.into_iter().map(app_json).collect()
    }

    pub(super) fn app_opening_files(&self, id: &str) -> Result<&Entry, CmdError> {
        let entry = self
            .apps
            .entry(id)
            .ok_or_else(|| CmdError::not_found(format!("no app {id}")))?;
        if !takes_files(entry) {
            return Err(CmdError::bad_request(format!("{id} opens no files")));
        }
        Ok(entry)
    }

    pub(super) fn set_default(&self, mime: &str, app: &str) -> Result<(), CmdError> {
        self.set_defaults(&[mime], app)
    }

    pub(super) fn set_defaults(&self, mimes: &[&str], app: &str) -> Result<(), CmdError> {
        self.app_opening_files(app)?;
        let mimes: Vec<&str> = mimes
            .iter()
            .map(|mime| self.types.canonical(mime))
            .collect();
        let user_list = self.search.user_list();
        let mut list = read_list(&user_list)?.unwrap_or_default();
        for mime in &mimes {
            let is_type = |key: &str| self.types.canonical(key) == *mime;
            list.set(Group::Defaults, mime, is_type, &[app.to_string()]);
            let added = app_first(&list, Group::Added, is_type, app);
            list.set(Group::Added, mime, is_type, &added);
            let removed = without_app(&list, Group::Removed, is_type, app);
            list.set(Group::Removed, mime, is_type, &removed);
        }
        write_list(&list, &user_list)?;
        for desktop_list in self.search.user_desktop_lists(LIST_NAME) {
            let Some(mut list) = read_list(&desktop_list)? else {
                continue;
            };
            let shadowing: Vec<&str> = mimes
                .iter()
                .copied()
                .filter(|mime| list.has(Group::Defaults, |key| self.types.canonical(key) == *mime))
                .collect();
            if shadowing.is_empty() {
                continue;
            }
            for mime in shadowing {
                let is_type = |key: &str| self.types.canonical(key) == mime;
                list.set(Group::Defaults, mime, is_type, &[app.to_string()]);
            }
            write_list(&list, &desktop_list)?;
        }
        Ok(())
    }

    pub(super) fn remember(&self, app: &str, mimes: &[String]) -> Result<(), CmdError> {
        let user_list = self.search.user_list();
        let mut list = read_list(&user_list)?.unwrap_or_default();
        for mime in mimes {
            let is_type = |key: &str| self.types.canonical(key) == mime.as_str();
            let added = app_first(&list, Group::Added, is_type, app);
            list.set(Group::Added, mime, is_type, &added);
        }
        write_list(&list, &user_list)
    }
}

fn app_first(
    list: &MimeAppsList,
    group: Group,
    is_type: impl Fn(&str) -> bool,
    app: &str,
) -> Vec<String> {
    let mut ids = vec![app.to_string()];
    ids.extend(without_app(list, group, is_type, app));
    ids
}

fn without_app(
    list: &MimeAppsList,
    group: Group,
    is_type: impl Fn(&str) -> bool,
    app: &str,
) -> Vec<String> {
    let mut ids = list.ids(group, is_type);
    ids.retain(|id| id != app);
    ids
}

fn read_list(path: &Path) -> Result<Option<MimeAppsList>, CmdError> {
    MimeAppsList::read(path).map_err(|error| list_failed(path, &error))
}

fn write_list(list: &MimeAppsList, path: &Path) -> Result<(), CmdError> {
    list.write(path).map_err(|error| list_failed(path, &error))
}

pub(super) fn list_failed(path: &Path, error: &io::Error) -> CmdError {
    CmdError::new("failed", format!("{}: {error}", path.display()))
}

fn stamp_of(apps: &[Value]) -> String {
    let mut hasher = DefaultHasher::new();
    for app in apps {
        app.to_string().hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

pub(super) fn app_json(entry: &Entry) -> Value {
    json!({
        "id": entry.id,
        "name": entry.name,
        "icon": entry.icon,
        "terminal": entry.terminal,
    })
}
