use std::ffi::OsString;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::batch::{Batch, MOST_INSIDE};
use super::checks::Row;
use crate::util::wire_path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlannedRename {
    #[serde(with = "wire_path::one")]
    pub from: PathBuf,
    #[serde(with = "wire_path::one")]
    pub to: OsString,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Refusal {
    #[error("Names inside an archive are changed one at a time")]
    InsideAnArchive,
    #[error("{0}")]
    BadPattern(String),
    #[error("Over {} items are inside these folders", MOST_INSIDE)]
    TooMany,
    #[error("{count} of the new names can't be used")]
    BadNames { count: usize },
}

pub(super) fn planned_renames(batch: &Batch, rows: &[Row]) -> Result<Vec<PlannedRename>, Refusal> {
    if batch.capped {
        return Err(Refusal::TooMany);
    }
    let bad = rows.iter().filter(|row| row.bad.is_some()).count();
    if bad > 0 {
        return Err(Refusal::BadNames { count: bad });
    }
    Ok(batch
        .items
        .iter()
        .zip(rows)
        .filter(|(_, row)| row.changed)
        .map(|(item, row)| PlannedRename {
            from: item.path.clone(),
            to: row.new_name.clone(),
        })
        .collect())
}
