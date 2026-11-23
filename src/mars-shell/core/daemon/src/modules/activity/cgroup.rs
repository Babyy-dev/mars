use std::fs;
use std::path::Path;
use std::time::Duration;

const CPU_STAT: &str = "cpu.stat";
const MEMORY_STAT: &str = "memory.stat";
const PROCS: &str = "cgroup.procs";
const CPU_USAGE: &str = "usage_usec";
const PRIVATE_MEMORY: [&str; 2] = ["anon", "kernel"];

#[must_use]
pub(super) fn cpu_time(dir: &Path) -> Option<Duration> {
    let cpu_stat = fs::read_to_string(dir.join(CPU_STAT)).ok()?;
    Some(Duration::from_micros(
        keyed_number(&cpu_stat, CPU_USAGE).unwrap_or(0),
    ))
}

#[must_use]
pub(super) fn private_memory_bytes(dir: &Path) -> u64 {
    let memory_stat = fs::read_to_string(dir.join(MEMORY_STAT)).unwrap_or_default();
    PRIVATE_MEMORY
        .iter()
        .filter_map(|key| keyed_number(&memory_stat, key))
        .sum()
}

fn keyed_number(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once(' ')?;
        (name == key).then(|| value.trim().parse().ok()).flatten()
    })
}

#[must_use]
pub(super) fn pids_under(dir: &Path) -> Vec<u32> {
    let mut pids: Vec<u32> = fs::read_to_string(dir.join(PROCS))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect();
    for child in child_cgroups(dir) {
        pids.extend(pids_under(&dir.join(child)));
    }
    pids
}

#[must_use]
pub(super) fn child_cgroups(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_counts_anon_and_kernel_but_not_file_cache() {
        let dir = std::env::temp_dir().join(format!("activity-cgroup-{}", std::process::id()));
        let child = dir.join("child.scope");
        fs::create_dir_all(&child).unwrap();
        fs::write(
            dir.join(CPU_STAT),
            "usage_usec 2500000\nuser_usec 2000000\n",
        )
        .unwrap();
        fs::write(
            dir.join(MEMORY_STAT),
            "anon 1000\nfile 900000\nkernel 24\nkernel_stack 8\n",
        )
        .unwrap();
        fs::write(dir.join(PROCS), "10\n11\n").unwrap();
        fs::write(child.join(PROCS), "12\n").unwrap();
        let cpu = cpu_time(&dir);
        let memory = private_memory_bytes(&dir);
        let pids = pids_under(&dir);
        let missing = cpu_time(&dir.join("gone.service"));
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(cpu, Some(Duration::from_millis(2500)));
        assert_eq!(memory, 1024);
        assert_eq!(pids, [10, 11, 12]);
        assert_eq!(missing, None);
    }
}
