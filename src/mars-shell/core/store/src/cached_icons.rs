use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use mars_store_catalog::IconHash;

const ICON_FOLDER: &str = "icons";

pub(crate) struct CachedIcons {
    images: PathBuf,
    names: HashSet<String>,
    missing: RefCell<Vec<IconHash>>,
}

#[must_use]
pub(crate) fn icon_path(images: &Path, icon: IconHash) -> PathBuf {
    images.join(ICON_FOLDER).join(icon.file_name())
}

impl CachedIcons {
    #[must_use]
    pub(crate) fn scanned(images: &Path) -> CachedIcons {
        let names = fs::read_dir(images.join(ICON_FOLDER))
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        CachedIcons {
            images: images.to_path_buf(),
            names,
            missing: RefCell::default(),
        }
    }

    #[must_use]
    pub(crate) fn url(&self, icon: Option<IconHash>) -> String {
        let Some(icon) = icon else {
            return String::new();
        };
        if !self.names.contains(&icon.file_name()) {
            self.missing.borrow_mut().push(icon);
            return String::new();
        }
        format!("file://{}", icon_path(&self.images, icon).display())
    }

    #[must_use]
    pub(crate) fn take_missing(&self) -> Vec<IconHash> {
        self.missing.take()
    }

    pub(crate) fn landed(&mut self, icon: IconHash) {
        self.names.insert(icon.file_name());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_lives_under_icons_named_by_its_hash() {
        let icon = IconHash::of_png(b"png");
        let path = icon_path(Path::new("/cache/mars/store/images"), icon);
        assert_eq!(
            path,
            PathBuf::from(format!("/cache/mars/store/images/icons/{icon}.png"))
        );
    }

    #[test]
    fn a_missing_icon_shows_nothing_until_it_lands() {
        let mut icons = CachedIcons::scanned(Path::new("/nonexistent/images"));
        let icon = IconHash::of_png(b"png");
        assert_eq!(icons.url(Some(icon)), "");
        assert_eq!(icons.take_missing(), vec![icon]);
        icons.landed(icon);
        assert!(
            icons
                .url(Some(icon))
                .ends_with(&format!("icons/{icon}.png"))
        );
        assert!(icons.take_missing().is_empty());
    }
}
