use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

const DESC: &str = "desc";
const NAME_FIELD: &str = "%NAME%";
const VERSION_FIELD: &str = "%VERSION%";
const INSTALL_DATE_FIELD: &str = "%INSTALLDATE%";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct InstalledPackage {
    pub(super) version: String,
    pub(super) installed_at: i64,
}

#[derive(Debug, Default)]
pub(super) struct Installed {
    names: HashSet<String>,
    read: HashMap<String, InstalledPackage>,
}

impl Installed {
    #[must_use]
    pub(super) fn has(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    #[must_use]
    pub(super) fn package(&self, name: &str) -> Option<&InstalledPackage> {
        self.read.get(name)
    }
}

#[must_use]
pub(super) fn read(local: &Path, wanted: impl Fn(&str) -> bool) -> Installed {
    let Ok(entries) = fs::read_dir(local) else {
        return Installed::default();
    };
    let mut installed = Installed::default();
    for entry in entries.filter_map(Result::ok) {
        let folder = entry.file_name();
        let Some(name) = folder.to_str().and_then(package_name) else {
            continue;
        };
        if wanted(name)
            && let Some(package) = described(&entry.path().join(DESC), name)
        {
            installed.read.insert(name.to_string(), package);
        }
        installed.names.insert(name.to_string());
    }
    installed
}

pub(super) fn package_name(folder: &str) -> Option<&str> {
    let (rest, _release) = folder.rsplit_once('-')?;
    let (name, _version) = rest.rsplit_once('-')?;
    Some(name)
}

fn described(desc: &Path, name: &str) -> Option<InstalledPackage> {
    let text = fs::read_to_string(desc).ok()?;
    let field = |header: &str| {
        let mut lines = text.lines();
        lines.find(|line| *line == header)?;
        lines.next()
    };
    if field(NAME_FIELD)? != name {
        return None;
    }
    Some(InstalledPackage {
        version: field(VERSION_FIELD)?.to_string(),
        installed_at: field(INSTALL_DATE_FIELD)?.parse().ok()?,
    })
}
