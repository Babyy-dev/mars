use std::fs;
use std::path::Path;
use std::time::Duration;

const USER_TIME_AFTER_NAME: usize = 11;
const SYSTEM_TIME_AFTER_NAME: usize = 12;
const REPLACED_EXECUTABLE: &str = " (deleted)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProcessReading {
    pub cpu_time: Duration,
    pub memory_bytes: u64,
}

impl ProcessReading {
    #[must_use]
    pub(super) fn of(proc_root: &Path, pid: u32) -> Option<ProcessReading> {
        let process = proc_root.join(pid.to_string());
        let stat = fs::read_to_string(process.join("stat")).ok()?;
        let statm = fs::read_to_string(process.join("statm")).ok()?;
        Some(ProcessReading {
            cpu_time: cpu_time(&stat, rustix::param::clock_ticks_per_second())?,
            memory_bytes: private_bytes(&statm, page_bytes())?,
        })
    }
}

#[must_use]
pub(super) fn process_name(proc_root: &Path, pid: u32) -> String {
    fs::read_to_string(proc_root.join(pid.to_string()).join("comm"))
        .map(|name| name.trim().to_string())
        .unwrap_or_default()
}

#[must_use]
pub(super) fn executable_name(proc_root: &Path, pid: u32) -> Option<String> {
    let executable = fs::read_link(proc_root.join(pid.to_string()).join("exe")).ok()?;
    let name = executable.file_name()?.to_str()?;
    Some(name.trim_end_matches(REPLACED_EXECUTABLE).to_string())
}

fn page_bytes() -> u64 {
    u64::try_from(rustix::param::page_size()).expect("a page size fits in 64 bits")
}

fn cpu_time(stat: &str, ticks_per_second: u64) -> Option<Duration> {
    let (_, after_name) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = after_name.split_whitespace().collect();
    let ticks = |index: usize| fields.get(index)?.parse::<u64>().ok();
    let total = ticks(USER_TIME_AFTER_NAME)? + ticks(SYSTEM_TIME_AFTER_NAME)?;
    let nanos_per_tick = Duration::from_secs(1).as_nanos() / u128::from(ticks_per_second);
    Some(Duration::from_nanos(
        u64::try_from(u128::from(total) * nanos_per_tick).ok()?,
    ))
}

fn private_bytes(statm: &str, page_bytes: u64) -> Option<u64> {
    let pages: Vec<u64> = statm
        .split_whitespace()
        .filter_map(|field| field.parse().ok())
        .collect();
    let resident = pages.get(1)?;
    let shared = pages.get(2)?;
    Some(resident.saturating_sub(*shared) * page_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_time_reads_past_a_name_with_spaces_and_parentheses() {
        let stat = "42 (Web (Content) 1) S 1 42 42 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 30 0";
        assert_eq!(cpu_time(stat, 100), Some(Duration::from_secs(3)));
    }

    #[test]
    fn private_memory_is_resident_less_shared_pages() {
        assert_eq!(
            private_bytes("5000 300 100 10 0 200 0", 4096),
            Some(200 * 4096)
        );
    }
}
