use std::path::Path;
use std::path::PathBuf;

use crate::util::sysfs;

const PROC_STAT: &str = "proc/stat";
const IDLE_FIELDS: [usize; 2] = [3, 4];
const COUNTED_FIELDS: usize = 8;

pub(super) struct MachineCpu {
    stat: PathBuf,
    ticks_per_second: f64,
}

impl MachineCpu {
    pub(super) fn new(root: &Path) -> MachineCpu {
        MachineCpu {
            stat: root.join(PROC_STAT),
            ticks_per_second: rustix::param::clock_ticks_per_second() as f64,
        }
    }

    pub(super) fn busy_seconds(&self) -> Option<f64> {
        let text = sysfs::text(&self.stat)?;
        let totals = text.lines().next()?.strip_prefix("cpu ")?;
        let busy_ticks: u64 = totals
            .split_whitespace()
            .take(COUNTED_FIELDS)
            .enumerate()
            .filter(|(field, _)| !IDLE_FIELDS.contains(field))
            .filter_map(|(_, ticks)| ticks.parse::<u64>().ok())
            .sum();
        Some(busy_ticks as f64 / self.ticks_per_second)
    }
}
