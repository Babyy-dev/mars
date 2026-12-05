use std::io;
use std::path::Path;

use crate::util::kept_lines::KeptLines;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Defaults,
    Added,
    Removed,
}

impl Group {
    fn name(self) -> &'static str {
        match self {
            Group::Defaults => "Default Applications",
            Group::Added => "Added Associations",
            Group::Removed => "Removed Associations",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct MimeAppsList {
    lines: KeptLines,
}

impl MimeAppsList {
    pub(super) fn read(path: &Path) -> io::Result<Option<MimeAppsList>> {
        Ok(KeptLines::read(path)?.map(|lines| MimeAppsList { lines }))
    }

    pub(super) fn entries(&self, group: Group) -> impl Iterator<Item = (&str, Vec<&str>)> {
        self.lines.values(group.name()).map(|(key, value)| {
            let ids = value.split(';').map(str::trim).filter(|id| !id.is_empty());
            (key, ids.collect())
        })
    }

    #[must_use]
    pub(super) fn ids(&self, group: Group, is_wanted_type: impl Fn(&str) -> bool) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        for (_, listed) in self.entries(group).filter(|(key, _)| is_wanted_type(key)) {
            for id in listed {
                if !ids.iter().any(|known| known == id) {
                    ids.push(id.to_string());
                }
            }
        }
        ids
    }

    #[must_use]
    pub(super) fn has(&self, group: Group, is_wanted_type: impl Fn(&str) -> bool) -> bool {
        self.lines
            .values(group.name())
            .any(|(key, _)| is_wanted_type(key))
    }

    pub(super) fn set(
        &mut self,
        group: Group,
        mime: &str,
        is_wanted_type: impl Fn(&str) -> bool,
        ids: &[String],
    ) {
        let value = (!ids.is_empty()).then(|| format!("{};", ids.join(";")));
        self.lines
            .set_where(group.name(), is_wanted_type, mime, value.as_deref());
    }

    pub(super) fn write(&self, path: &Path) -> io::Result<()> {
        self.lines.write(path)
    }
}
