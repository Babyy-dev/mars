use std::str::FromStr;
use std::sync::Arc;

use super::listing::Entry;
use super::mime::{self, MimeDb};
use crate::util::file_chooser::{self, Filter};

#[derive(Debug, PartialEq, Eq)]
enum Pattern {
    Glob(String),
    Mime(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct PickFilter {
    pub name: String,
    patterns: Vec<Pattern>,
}

impl From<&Filter> for PickFilter {
    fn from(filter: &Filter) -> PickFilter {
        let patterns = filter.patterns.iter().map(|pattern| match pattern {
            file_chooser::Pattern::Glob(glob) => Pattern::Glob(glob.to_lowercase()),
            file_chooser::Pattern::Mime(mime) => Pattern::Mime(mime.clone()),
        });
        PickFilter {
            name: filter.name.clone(),
            patterns: patterns.collect(),
        }
    }
}

impl PickFilter {
    #[must_use]
    pub(super) fn takes(&self, name: &str, mime: &str, db: &MimeDb) -> bool {
        let lower = name.to_lowercase();
        self.patterns.iter().any(|pattern| match pattern {
            Pattern::Glob(glob) => mime::glob_matches(glob, &lower),
            Pattern::Mime(wanted) => db.is_a(mime, wanted),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FilterName {
    All,
    Folders,
    Pick { pick: String, index: usize },
}

impl FromStr for FilterName {
    type Err = ();

    fn from_str(text: &str) -> Result<FilterName, ()> {
        match text {
            "all" => Ok(FilterName::All),
            "folders" => Ok(FilterName::Folders),
            _ => {
                let (pick, index) = text.rsplit_once('.').ok_or(())?;
                Ok(FilterName::Pick {
                    pick: pick.to_string(),
                    index: index.parse().map_err(|_| ())?,
                })
            }
        }
    }
}

#[derive(Clone)]
pub(super) enum RowFilter {
    All,
    Folders,
    Pick(Arc<PickFilter>),
}

impl RowFilter {
    #[must_use]
    pub(super) fn is_same(&self, other: &RowFilter) -> bool {
        match (self, other) {
            (RowFilter::All, RowFilter::All) | (RowFilter::Folders, RowFilter::Folders) => true,
            (RowFilter::Pick(one), RowFilter::Pick(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }

    #[must_use]
    pub(super) fn matches(&self, entry: &Entry, db: &MimeDb) -> bool {
        match self {
            RowFilter::All => true,
            RowFilter::Folders => entry.is_folder(),
            RowFilter::Pick(filter) => {
                entry.is_folder() || filter.takes(&entry.name, &entry.mime, db)
            }
        }
    }
}
