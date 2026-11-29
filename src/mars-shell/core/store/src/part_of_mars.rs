use std::collections::HashMap;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

const LISTED_FILE: &str = "mars/store/part-of-mars";
const REMOVED_FILE: &str = "/var/lib/mars-store/removed";
const OPTIONAL_MARK: &str = "optional";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Listing {
    Kept,
    Optional,
}

#[derive(Default)]
pub(crate) struct PartOfMars {
    listed: HashMap<String, Listing>,
    removed: HashSet<String>,
}

impl PartOfMars {
    #[must_use]
    pub(crate) fn read() -> PartOfMars {
        let state_home = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| {
                PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/state")
            });
        PartOfMars::parsed(
            &text_or_empty(&state_home.join(LISTED_FILE)),
            &text_or_empty(Path::new(REMOVED_FILE)),
        )
    }

    fn parsed(listed: &str, removed: &str) -> PartOfMars {
        let listed = listed
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                let name = words.next()?;
                let listing = if words.next() == Some(OPTIONAL_MARK) {
                    Listing::Optional
                } else {
                    Listing::Kept
                };
                Some((name.to_string(), listing))
            })
            .collect();
        let removed = removed.split_whitespace().map(String::from).collect();
        PartOfMars { listed, removed }
    }

    #[must_use]
    pub(crate) fn includes(&self, package: &str) -> bool {
        self.listed.contains_key(package) && !self.removed.contains(package)
    }

    #[must_use]
    pub(crate) fn lets_remove(&self, package: &str) -> bool {
        self.listed.get(package) != Some(&Listing::Kept)
    }
}

fn text_or_empty(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => {
            log::warn!("reading {}: {error}", path.display());
            String::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_and_unlisted_packages_may_go_and_removed_ones_leave_mars() {
        let mars = PartOfMars::parsed(
            "hyprland\nmpv optional\nzen-browser-bin optional\n",
            "mpv\n",
        );
        assert!(mars.includes("hyprland"));
        assert!(mars.includes("zen-browser-bin"));
        assert!(!mars.includes("mpv"));
        assert!(!mars.includes("firefox"));
        assert!(!mars.lets_remove("hyprland"));
        assert!(mars.lets_remove("zen-browser-bin"));
        assert!(mars.lets_remove("firefox"));
    }
}
