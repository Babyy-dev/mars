use std::fmt;
use std::str::FromStr;

use thiserror::Error;

pub const COLLECTION_FORMS: &str = "\"owner/repo\" or \"owner/repo/folder\"";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Collection(String);

#[derive(Debug, Error)]
#[error("{0:?} isn't {forms}", forms = COLLECTION_FORMS)]
pub struct NotACollection(String);

#[must_use]
fn is_name_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[must_use]
pub(crate) fn repo_and_rest(path: &str) -> (&str, Option<&str>) {
    match path.match_indices('/').nth(1) {
        Some((slash, _)) => (&path[..slash], Some(&path[slash + 1..])),
        None => (path, None),
    }
}

#[must_use]
pub fn is_inside(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

impl FromStr for Collection {
    type Err = NotACollection;

    fn from_str(name: &str) -> Result<Collection, NotACollection> {
        let well_formed = name.split('/').count() >= 2 && name.split('/').all(is_name_part);
        if well_formed {
            Ok(Collection(name.to_owned()))
        } else {
            Err(NotACollection(name.to_owned()))
        }
    }
}

impl fmt::Display for Collection {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl Collection {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn repo(&self) -> &str {
        repo_and_rest(&self.0).0
    }

    #[must_use]
    pub fn folder(&self) -> Option<&str> {
        repo_and_rest(&self.0).1
    }

    #[must_use]
    pub fn holds(&self, path_in_repo: &str) -> bool {
        self.folder()
            .is_none_or(|folder| is_inside(path_in_repo, folder))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_owner_slash_repo_or_a_folder_in_it_is_a_collection() {
        for bad in ["walls", "../x", "a/..", "a/b/../c", "a/b/", "a/b/c d", ""] {
            assert!(bad.parse::<Collection>().is_err(), "{bad}");
        }
        for good in [
            "dharmx/walls",
            "krishna4a6av/Wallpapers/Oxocarbon",
            "a/b/c/d",
        ] {
            assert_eq!(good.parse::<Collection>().unwrap().as_str(), good);
        }
    }

    #[test]
    fn a_collection_is_a_repo_and_maybe_a_folder_in_it() {
        let whole: Collection = "dharmx/walls".parse().unwrap();
        assert_eq!((whole.repo(), whole.folder()), ("dharmx/walls", None));
        assert!(whole.holds("anywhere/a.png"));
        let nested: Collection = "a/b/c/d".parse().unwrap();
        assert_eq!((nested.repo(), nested.folder()), ("a/b", Some("c/d")));
        assert!(nested.holds("c/d/e.png"));
        assert!(!nested.holds("c/dx/e.png"));
    }

    #[test]
    fn a_path_is_inside_a_folder_only_past_a_whole_part() {
        assert!(is_inside("dharmx/walls/lfs/a lake.jpg", "dharmx/walls/lfs"));
        assert!(is_inside("dharmx/walls/lfs/a lake.jpg", "dharmx/walls"));
        assert!(!is_inside("dharmx/walls/lfs/a lake.jpg", "dharmx/walls/l"));
        assert!(!is_inside("dharmx/wallsx/a.jpg", "dharmx/walls"));
    }
}
