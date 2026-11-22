use std::fs;
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};

use crate::util::sysfs;

const PACKAGE_ENERGY: &str = "sys/class/powercap/intel-rapl:0";
const KIB_PER_MIB: f64 = 1024.0;
const MICROJOULES_PER_JOULE: f64 = 1e6;
const PERCENT: f64 = 100.0;
const TENTHS: f64 = 10.0;
const FIELDS_BEFORE_UTIME: usize = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Energy {
    microjoules: u64,
    wraps_at: u64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Sample {
    at: Instant,
    pid: u32,
    cpu_ticks: u64,
    resident_kib: u64,
    energy: Option<Energy>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Usage {
    pub cpu: f64,
    pub memory_mb: f64,
    pub watts: Option<f64>,
}

fn number_in(path: &Path) -> Option<u64> {
    sysfs::int(path).and_then(|number| u64::try_from(number).ok())
}

fn cpu_ticks(stat: &str) -> Option<u64> {
    let (_, after_name) = stat.rsplit_once(')')?;
    let mut fields = after_name.split_whitespace().skip(FIELDS_BEFORE_UTIME);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(user + system)
}

fn resident_kib(status: &str) -> Option<u64> {
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?;
    line.split_whitespace().next()?.parse().ok()
}

fn package_energy(root: &Path) -> Option<Energy> {
    let folder = root.join(PACKAGE_ENERGY);
    Some(Energy {
        microjoules: number_in(&folder.join("energy_uj"))?,
        wraps_at: number_in(&folder.join("max_energy_range_uj")).unwrap_or(0),
    })
}

fn tenths(number: f64) -> f64 {
    (number * TENTHS).round() / TENTHS
}

impl Sample {
    #[must_use]
    pub(super) fn of_stream(root: &Path, pid: u32) -> Option<Sample> {
        let process = root.join("proc").join(pid.to_string());
        let stat = fs::read_to_string(process.join("stat")).ok()?;
        let status = fs::read_to_string(process.join("status")).ok()?;
        Some(Sample {
            at: Instant::now(),
            pid,
            cpu_ticks: cpu_ticks(&stat)?,
            resident_kib: resident_kib(&status)?,
            energy: package_energy(root),
        })
    }

    #[must_use]
    pub(super) fn pid(&self) -> u32 {
        self.pid
    }

    #[must_use]
    pub(super) fn usage_since(&self, earlier: &Sample, ticks_per_second: u64) -> Usage {
        let seconds = self.at.duration_since(earlier.at).as_secs_f64();
        let ticks = self.cpu_ticks.saturating_sub(earlier.cpu_ticks) as f64;
        let cpu = ticks / ticks_per_second as f64 / seconds * PERCENT;
        let watts = match (earlier.energy, self.energy) {
            (Some(before), Some(after)) => {
                let grown = if after.microjoules >= before.microjoules {
                    after.microjoules - before.microjoules
                } else {
                    (after.microjoules + before.wraps_at).saturating_sub(before.microjoules)
                };
                Some(tenths(grown as f64 / MICROJOULES_PER_JOULE / seconds))
            }
            _ => None,
        };
        Usage {
            cpu: tenths(cpu),
            memory_mb: (self.resident_kib as f64 / KIB_PER_MIB).round(),
            watts,
        }
    }
}

impl Usage {
    #[must_use]
    pub(super) fn to_json(self) -> Value {
        json!({"cpu": self.cpu, "memory_mb": self.memory_mb, "watts": self.watts})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_streams_times_are_read_past_a_name_with_spaces_and_brackets() {
        let stat = "4242 (mars-camera) s) S 1 4242 4242 0 -1 4194560 100 0 0 0 250 70 0 0 20 0";
        assert_eq!(cpu_ticks(stat), Some(320));
        assert_eq!(
            resident_kib("Name:\tx\nVmRSS:\t  227328 kB\nVmSwap: 0 kB\n"),
            Some(227_328)
        );
    }
}
