use std::fs;
use std::path::Path;
use std::path::PathBuf;

const CPUS: &str = "sys/devices/system/cpu";
const CPU_PREFIX: &str = "cpu";
const CURRENT_FREQUENCY: &str = "cpufreq/scaling_cur_freq";
const KHZ_PER_GHZ: f64 = 1_000_000.0;

#[derive(Debug)]
pub(super) struct CpuClock {
    frequency_files: Vec<PathBuf>,
}

impl CpuClock {
    #[must_use]
    pub(super) fn open(root: &Path) -> CpuClock {
        let Ok(entries) = fs::read_dir(root.join(CPUS)) else {
            return CpuClock {
                frequency_files: Vec::new(),
            };
        };
        let mut frequency_files: Vec<PathBuf> = entries
            .flatten()
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                name.strip_prefix(CPU_PREFIX)
                    .is_some_and(|number| number.bytes().all(|b| b.is_ascii_digit()))
            })
            .map(|entry| entry.path().join(CURRENT_FREQUENCY))
            .filter(|file| file.exists())
            .collect();
        frequency_files.sort();
        CpuClock { frequency_files }
    }

    #[must_use]
    pub(super) fn ghz(&self) -> Option<f64> {
        let khz: Vec<f64> = self
            .frequency_files
            .iter()
            .filter_map(|file| fs::read_to_string(file).ok()?.trim().parse::<u32>().ok())
            .map(f64::from)
            .collect();
        let count = u32::try_from(khz.len()).ok().filter(|count| *count > 0)?;
        Some(khz.iter().sum::<f64>() / f64::from(count) / KHZ_PER_GHZ)
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process;

    use super::*;

    #[test]
    fn the_clock_is_the_mean_of_every_thread_in_ghz() {
        let root = env::temp_dir().join(format!("activity-cpu-clock-{}", process::id()));
        drop(fs::remove_dir_all(&root));
        for (thread, khz) in [("cpu0", "1000000"), ("cpu1", "3000000")] {
            let folder = root.join(CPUS).join(thread).join("cpufreq");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("scaling_cur_freq"), format!("{khz}\n")).unwrap();
        }
        let elsewhere = root.join(CPUS).join("cpufreq/cpufreq");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("scaling_cur_freq"), "9000000\n").unwrap();
        let ghz = CpuClock::open(&root).ghz();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(ghz, Some(2.0));
    }
}
