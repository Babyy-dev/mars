use crate::run::{Mode, Outcome};
use crate::survey::SurveyedFile;
use crate::totals::Totals;

const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
const UNIT_STEP: f64 = 1000.0;

#[must_use]
pub(crate) fn job_line(name: &str, mode: Mode, outcome: &Outcome) -> String {
    let verb = match mode {
        Mode::Remove => "removed",
        Mode::DryRun => "would remove",
    };
    let removed = Totals::of(&outcome.removed);
    format!(
        "{name}: {verb} {}, {}; {} in {} left",
        files(removed.files),
        size(removed.bytes),
        size(outcome.left.bytes),
        files(outcome.left.files),
    )
}

#[must_use]
pub(crate) fn would_remove_line(file: &SurveyedFile) -> String {
    format!(
        "would remove {} ({})",
        file.path.display(),
        size(file.bytes)
    )
}

fn files(count: u64) -> String {
    if count == 1 {
        "1 file".to_string()
    } else {
        format!("{count} files")
    }
}

fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= UNIT_STEP && unit + 1 < UNITS.len() {
        value /= UNIT_STEP;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
