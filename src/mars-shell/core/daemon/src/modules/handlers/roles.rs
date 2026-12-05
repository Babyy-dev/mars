use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::commands::{Read, app_json};
use super::terminals;
use crate::mailbox::CmdError;
use crate::util::desktop::Entry;

#[derive(Clone, Copy)]
enum Types {
    Listed(&'static [&'static str]),
    Family {
        prefix: &'static str,
        shown_by: &'static str,
    },
    Terminal,
}

struct Role {
    key: &'static str,
    types: Types,
}

const ROLES: [Role; 9] = [
    Role {
        key: "browser",
        types: Types::Listed(&[
            "x-scheme-handler/http",
            "x-scheme-handler/https",
            "text/html",
        ]),
    },
    Role {
        key: "mail",
        types: Types::Listed(&["x-scheme-handler/mailto"]),
    },
    Role {
        key: "files",
        types: Types::Listed(&["inode/directory"]),
    },
    Role {
        key: "terminal",
        types: Types::Terminal,
    },
    Role {
        key: "text",
        types: Types::Listed(&["text/plain"]),
    },
    Role {
        key: "images",
        types: Types::Family {
            prefix: "image/",
            shown_by: "image/png",
        },
    },
    Role {
        key: "video",
        types: Types::Family {
            prefix: "video/",
            shown_by: "video/mp4",
        },
    },
    Role {
        key: "music",
        types: Types::Family {
            prefix: "audio/",
            shown_by: "audio/mpeg",
        },
    },
    Role {
        key: "pdf",
        types: Types::Listed(&["application/pdf"]),
    },
];

impl Read {
    #[must_use]
    pub(super) fn roles(&self) -> Value {
        let roles: Vec<Value> = ROLES
            .iter()
            .map(|role| {
                let (current, apps) = self.role_apps(role.types);
                let choices: Vec<Value> = apps.into_iter().map(app_json).collect();
                json!({"role": role.key, "current": current, "choices": choices})
            })
            .collect();
        json!({ "roles": roles })
    }

    pub(super) fn set_role(&self, key: &str, app: &str) -> Result<(), CmdError> {
        let role = ROLES
            .iter()
            .find(|role| role.key == key)
            .ok_or_else(|| CmdError::bad_request(format!("role: no role {key}")))?;
        match role.types {
            Types::Listed(types) => self.set_defaults(types, app),
            Types::Family { prefix, .. } => {
                let entry = self.app_opening_files(app)?;
                let types = self.family_types(entry, prefix);
                if types.is_empty() {
                    return Err(CmdError::bad_request(format!(
                        "{app} opens no {prefix} files"
                    )));
                }
                self.set_defaults(&types, app)
            }
            Types::Terminal => {
                let entry = self
                    .apps
                    .entry(app)
                    .filter(|entry| terminals::is_terminal(entry))
                    .ok_or_else(|| CmdError::not_found(format!("no terminal {app}")))?;
                terminals::choose(&self.search, entry)
            }
        }
    }

    fn role_apps(&self, types: Types) -> (Option<String>, Vec<&Entry>) {
        match types {
            Types::Listed(types) => self.typed_apps(types[0]),
            Types::Family { prefix, shown_by } => {
                let (shown, mut apps) = self.typed_apps(shown_by);
                let nobody_named = HashSet::new();
                let mut types: HashSet<&str> = HashSet::new();
                for entry in self.apps.entries() {
                    let declared = self.family_types(entry, prefix);
                    if declared.is_empty() {
                        continue;
                    }
                    if self.offered(entry, &nobody_named)
                        && !apps.iter().any(|app| app.id == entry.id)
                    {
                        apps.push(entry);
                    }
                    types.extend(declared);
                }
                let current = self.most_common_default(types, shown);
                by_name(&mut apps);
                (current, apps)
            }
            Types::Terminal => {
                let mut apps: Vec<&Entry> = self
                    .apps
                    .entries()
                    .iter()
                    .filter(|entry| {
                        terminals::is_terminal(entry) && entry.should_show(&self.search.desktops)
                    })
                    .collect();
                by_name(&mut apps);
                (terminals::chosen(), apps)
            }
        }
    }

    fn typed_apps(&self, mime: &str) -> (Option<String>, Vec<&Entry>) {
        let choices = self.choices(mime);
        let mut apps: Vec<&Entry> = Vec::new();
        for id in choices.default.iter().chain(&choices.recommended) {
            if let Some(entry) = self.apps.entry(id)
                && self.offered(entry, &choices.named)
                && !apps.iter().any(|app| app.id == entry.id)
            {
                apps.push(entry);
            }
        }
        by_name(&mut apps);
        (choices.default, apps)
    }

    fn most_common_default(&self, types: HashSet<&str>, shown: Option<String>) -> Option<String> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for mime in types {
            if let Some(id) = self.choices(mime).default {
                *counts.entry(id).or_default() += 1;
            }
        }
        let Some(most) = counts.values().max().copied() else {
            return shown;
        };
        if shown.as_ref().and_then(|id| counts.get(id)) == Some(&most) {
            return shown;
        }
        counts
            .into_iter()
            .filter(|(_, count)| *count == most)
            .map(|(id, _)| id)
            .min()
    }

    fn family_types<'read>(&'read self, entry: &'read Entry, prefix: &str) -> Vec<&'read str> {
        let mut types: Vec<&str> = Vec::new();
        for mime in &entry.mime_types {
            let mime = self.types.canonical(mime);
            if mime.starts_with(prefix) && !types.contains(&mime) {
                types.push(mime);
            }
        }
        types
    }
}

fn by_name(apps: &mut [&Entry]) {
    apps.sort_by_cached_key(|entry| entry.name.to_lowercase());
}
