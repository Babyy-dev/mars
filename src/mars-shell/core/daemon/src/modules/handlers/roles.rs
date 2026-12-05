use std::cmp::Reverse;
use std::collections::HashMap;

use serde_json::{Value, json};

use super::choices::{takes_files, takes_uris};
use super::commands::{Read, app_json};
use super::terminals;
use crate::mailbox::CmdError;
use crate::util::desktop::Entry;

const SCHEME_HANDLER: &str = "x-scheme-handler/";
const TEXT: &str = "text/plain";
const TEXT_FAMILY: &str = "text/";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Main,
    Types(&'static [&'static str]),
    Family(&'static str),
    Descends,
}

#[derive(Clone, Copy)]
struct MimeRole {
    main: &'static str,
    scope: Scope,
    category: Option<&'static str>,
}

#[derive(Clone, Copy)]
enum Target {
    Mime(MimeRole),
    Terminal,
}

struct Role {
    key: &'static str,
    target: Target,
}

const ROLES: [Role; 9] = [
    Role {
        key: "browser",
        target: Target::Mime(MimeRole {
            main: "x-scheme-handler/http",
            scope: Scope::Types(&[
                "x-scheme-handler/https",
                "text/html",
                "application/xhtml+xml",
            ]),
            category: Some("WebBrowser"),
        }),
    },
    Role {
        key: "mail",
        target: Target::Mime(MimeRole {
            main: "x-scheme-handler/mailto",
            scope: Scope::Main,
            category: Some("Email"),
        }),
    },
    Role {
        key: "files",
        target: Target::Mime(MimeRole {
            main: "inode/directory",
            scope: Scope::Main,
            category: Some("FileManager"),
        }),
    },
    Role {
        key: "terminal",
        target: Target::Terminal,
    },
    Role {
        key: "text",
        target: Target::Mime(MimeRole {
            main: TEXT,
            scope: Scope::Descends,
            category: Some("TextEditor"),
        }),
    },
    Role {
        key: "images",
        target: Target::Mime(MimeRole {
            main: "image/png",
            scope: Scope::Family("image/"),
            category: None,
        }),
    },
    Role {
        key: "video",
        target: Target::Mime(MimeRole {
            main: "video/mp4",
            scope: Scope::Family("video/"),
            category: None,
        }),
    },
    Role {
        key: "music",
        target: Target::Mime(MimeRole {
            main: "audio/mpeg",
            scope: Scope::Family("audio/"),
            category: None,
        }),
    },
    Role {
        key: "pdf",
        target: Target::Mime(MimeRole {
            main: "application/pdf",
            scope: Scope::Main,
            category: None,
        }),
    },
];

impl MimeRole {
    fn accepts(self, entry: &Entry) -> bool {
        if self.main.starts_with(SCHEME_HANDLER) {
            takes_uris(entry)
        } else {
            takes_files(entry)
        }
    }

    fn carries_category(self, entry: &Entry) -> bool {
        self.category
            .is_some_and(|category| entry.categories.iter().any(|known| known == category))
    }
}

impl Read {
    #[must_use]
    pub(super) fn defaults(&self, chosen_terminal: Option<&str>) -> Value {
        let roles: Vec<Value> = ROLES
            .iter()
            .map(|role| match role.target {
                Target::Mime(mime_role) => self.mime_role_json(role.key, mime_role),
                Target::Terminal => self.terminal_role_json(role.key, chosen_terminal),
            })
            .collect();
        json!({ "roles": roles })
    }

    pub(super) fn set_role(&self, key: &str, app: &str) -> Result<(), CmdError> {
        let role = ROLES
            .iter()
            .find(|role| role.key == key)
            .ok_or_else(|| CmdError::bad_request(format!("role: no role {key}")))?;
        match role.target {
            Target::Mime(mime_role) => {
                let entry = self.app_opening_files(app)?;
                let holder = self.holder(mime_role);
                if !self
                    .role_choices(mime_role, holder)
                    .iter()
                    .any(|choice| choice.id == entry.id)
                {
                    return Err(CmdError::bad_request(format!("{app} is no {key} app")));
                }
                let types = self.types_to_write(mime_role, entry, holder);
                self.set_defaults(&types, app)
            }
            Target::Terminal => {
                let entry = self
                    .apps
                    .entry(app)
                    .filter(|entry| terminals::is_terminal(entry))
                    .ok_or_else(|| CmdError::not_found(format!("no terminal {app}")))?;
                terminals::choose(&self.search, entry)
            }
        }
    }

    fn holder(&self, role: MimeRole) -> Option<&Entry> {
        let id = self.choices(role.main).default?;
        self.apps.entry(&id)
    }

    fn mime_role_json(&self, key: &str, role: MimeRole) -> Value {
        let holder = self.holder(role);
        let choices: Vec<Value> = self
            .role_choices(role, holder)
            .into_iter()
            .map(app_json)
            .collect();
        let elsewhere = holder.map_or_else(Vec::new, |holder| self.elsewhere(role, holder));
        json!({
            "role": key,
            "app": holder.map(app_json),
            "choices": choices,
            "elsewhere": elsewhere,
        })
    }

    fn terminal_role_json(&self, key: &str, chosen: Option<&str>) -> Value {
        let mut apps: Vec<&Entry> = self
            .apps
            .entries()
            .iter()
            .filter(|entry| {
                terminals::is_terminal(entry) && entry.should_show(&self.search.desktops)
            })
            .collect();
        by_name(&mut apps);
        let app = chosen.map(|id| match self.apps.entry(id) {
            Some(entry) => app_json(entry),
            None => json!({
                "id": id,
                "name": id,
                "icon": null,
                "terminal": false,
                "installed": false,
            }),
        });
        let choices: Vec<Value> = apps.into_iter().map(app_json).collect();
        json!({"role": key, "app": app, "choices": choices, "elsewhere": []})
    }

    fn role_choices<'read>(
        &'read self,
        role: MimeRole,
        holder: Option<&'read Entry>,
    ) -> Vec<&'read Entry> {
        let choices = self.choices(role.main);
        let declaring = choices
            .recommended
            .iter()
            .chain(&choices.related)
            .filter_map(|id| self.apps.entry(id));
        let in_category = self
            .apps
            .entries()
            .iter()
            .filter(|entry| role.carries_category(entry));
        let mut apps: Vec<&Entry> = Vec::new();
        for entry in declaring.chain(in_category) {
            if self.offered(entry, &choices.named)
                && role.accepts(entry)
                && !apps.iter().any(|app| app.id == entry.id)
            {
                apps.push(entry);
            }
        }
        if let Some(holder) = holder
            && !apps.iter().any(|app| app.id == holder.id)
        {
            apps.push(holder);
        }
        by_name(&mut apps);
        apps
    }

    fn elsewhere(&self, role: MimeRole, holder: &Entry) -> Vec<Value> {
        let types = match role.scope {
            Scope::Descends => self.scope_types(role),
            Scope::Main | Scope::Types(_) | Scope::Family(_) => self.declared(role, holder),
        };
        let mut counts: HashMap<String, usize> = HashMap::new();
        for mime in types.into_iter().filter(|mime| *mime != role.main) {
            if let Some(id) = self.choices(mime).default
                && id != holder.id
                && !self.named_only_by_the_system(mime, &id)
            {
                *counts.entry(id).or_default() += 1;
            }
        }
        let mut others: Vec<(&Entry, usize)> = counts
            .into_iter()
            .filter_map(|(id, count)| Some((self.apps.entry(&id)?, count)))
            .collect();
        others.sort_by_cached_key(|(entry, count)| (Reverse(*count), entry.name.to_lowercase()));
        others
            .into_iter()
            .map(|(entry, count)| json!({"app": app_json(entry), "count": count}))
            .collect()
    }

    fn named_only_by_the_system(&self, mime: &str, id: &str) -> bool {
        !self
            .user_named_defaults(mime)
            .iter()
            .any(|named| named == id)
            && self.named_defaults(mime).iter().any(|named| named == id)
    }

    fn types_to_write(&self, role: MimeRole, entry: &Entry, holder: Option<&Entry>) -> Vec<&str> {
        let old = holder.map(|holder| holder.id.as_str());
        let again = old == Some(entry.id.as_str());
        let follows_the_old_app = role.scope == Scope::Descends;
        let declared = self.declared(role, entry);
        let mut types = vec![role.main];
        for mime in self.scope_types(role) {
            let declares = declared.contains(&mime);
            let user_named = self.user_named_defaults(mime);
            let pinned = user_named.first() == Some(&entry.id);
            let take = !pinned
                && match self.choices(mime).default {
                    None => declares,
                    Some(id) if id == entry.id => true,
                    Some(id) if Some(id.as_str()) == old => declares || follows_the_old_app,
                    Some(id) => {
                        (declares || (again && follows_the_old_app))
                            && (again || !user_named.contains(&id))
                    }
                };
            if take {
                types.push(mime);
            }
        }
        types
    }

    fn scope_types(&self, role: MimeRole) -> Vec<&str> {
        let found: Vec<&str> = match role.scope {
            Scope::Main => Vec::new(),
            Scope::Types(listed) => listed
                .iter()
                .map(|mime| self.types.canonical(mime))
                .collect(),
            Scope::Family(_) | Scope::Descends => self
                .apps
                .entries()
                .iter()
                .flat_map(|entry| self.declared(role, entry))
                .collect(),
        };
        let mut types: Vec<&str> = Vec::new();
        for mime in found {
            if mime != role.main && !types.contains(&mime) {
                types.push(mime);
            }
        }
        types
    }

    fn declared<'read>(&'read self, role: MimeRole, entry: &'read Entry) -> Vec<&'read str> {
        let mut types: Vec<&str> = Vec::new();
        for mime in &entry.mime_types {
            let mime = self.types.canonical(mime);
            if self.in_scope(role, mime) && !types.contains(&mime) {
                types.push(mime);
            }
        }
        types
    }

    fn in_scope(&self, role: MimeRole, mime: &str) -> bool {
        if mime == role.main {
            return true;
        }
        match role.scope {
            Scope::Main => false,
            Scope::Types(listed) => listed
                .iter()
                .any(|known| self.types.canonical(known) == mime),
            Scope::Family(prefix) => mime.starts_with(prefix),
            Scope::Descends => self.is_text(mime) && !self.owned_by_another_role(mime),
        }
    }

    fn is_text(&self, mime: &str) -> bool {
        mime.starts_with(TEXT_FAMILY) || self.types.lineage(mime).contains(&TEXT)
    }

    fn owned_by_another_role(&self, mime: &str) -> bool {
        let lineage = self.types.lineage(mime);
        ROLES.iter().any(|role| {
            let Target::Mime(other) = role.target else {
                return false;
            };
            other.scope != Scope::Descends
                && lineage.iter().any(|known| self.in_scope(other, known))
        })
    }
}

fn by_name(apps: &mut [&Entry]) {
    apps.sort_by_cached_key(|entry| entry.name.to_lowercase());
}
