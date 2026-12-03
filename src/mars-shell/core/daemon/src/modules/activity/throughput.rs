use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

const DISKS: &str = "sys/block";
const INTERFACES: &str = "sys/class/net";
const HARDWARE_LINK: &str = "device";
const DISK_STAT: &str = "stat";
const RECEIVED: &str = "statistics/rx_bytes";
const SENT: &str = "statistics/tx_bytes";
const SECTORS_READ_FIELD: usize = 2;
const SECTORS_WRITTEN_FIELD: usize = 6;
const BYTES_PER_SECTOR: u64 = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BytesMoved {
    disk: u64,
    received: u64,
    sent: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Traffic {
    pub down_bytes_per_second: f64,
    pub up_bytes_per_second: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rates {
    pub disk_bytes_per_second: f64,
    pub network: Option<Traffic>,
}

#[derive(Debug)]
pub(super) struct Throughput {
    disks: Vec<PathBuf>,
    interfaces: Vec<PathBuf>,
    counted: Option<BytesMoved>,
}

impl Throughput {
    #[must_use]
    pub(super) fn open(root: &Path) -> Throughput {
        Throughput {
            disks: hardware_entries(&root.join(DISKS)),
            interfaces: hardware_entries(&root.join(INTERFACES)),
            counted: None,
        }
    }

    pub(super) fn rates(&mut self, elapsed: Duration) -> Option<Rates> {
        let now = self.counts();
        let before = self.counted.replace(now)?;
        if elapsed.is_zero() {
            return None;
        }
        let per_second = |earlier: u64, later: u64| bytes_per_second(earlier, later, elapsed);
        let network = (!self.interfaces.is_empty()).then(|| Traffic {
            down_bytes_per_second: per_second(before.received, now.received),
            up_bytes_per_second: per_second(before.sent, now.sent),
        });
        Some(Rates {
            disk_bytes_per_second: per_second(before.disk, now.disk),
            network,
        })
    }

    fn counts(&self) -> BytesMoved {
        let counter = |file: PathBuf| -> u64 {
            fs::read_to_string(file)
                .ok()
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(0)
        };
        BytesMoved {
            disk: self
                .disks
                .iter()
                .filter_map(|disk| fs::read_to_string(disk.join(DISK_STAT)).ok())
                .map(|stat| disk_bytes(&stat))
                .sum(),
            received: self
                .interfaces
                .iter()
                .map(|interface| counter(interface.join(RECEIVED)))
                .sum(),
            sent: self
                .interfaces
                .iter()
                .map(|interface| counter(interface.join(SENT)))
                .sum(),
        }
    }
}

fn hardware_entries(class: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(class) else {
        return Vec::new();
    };
    let mut hardware: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|entry| entry.join(HARDWARE_LINK).exists())
        .collect();
    hardware.sort();
    hardware
}

fn disk_bytes(stat: &str) -> u64 {
    let fields: Vec<&str> = stat.split_whitespace().collect();
    let sectors = |index: usize| -> u64 {
        fields
            .get(index)
            .and_then(|field| field.parse().ok())
            .unwrap_or(0)
    };
    (sectors(SECTORS_READ_FIELD) + sectors(SECTORS_WRITTEN_FIELD)) * BYTES_PER_SECTOR
}

fn bytes_per_second(earlier: u64, later: u64, elapsed: Duration) -> f64 {
    later
        .checked_sub(earlier)
        .map_or(0.0, |moved| moved as f64 / elapsed.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process;

    use super::*;

    const HALF_A_SECOND: Duration = Duration::from_millis(500);

    fn machine(case: &str) -> PathBuf {
        let root = env::temp_dir().join(format!("activity-throughput-{}-{case}", process::id()));
        drop(fs::remove_dir_all(&root));
        root
    }

    fn disk(root: &Path, name: &str, hardware: bool, sectors_read: u64, sectors_written: u64) {
        let folder = root.join(DISKS).join(name);
        fs::create_dir_all(&folder).unwrap();
        if hardware {
            fs::create_dir_all(folder.join(HARDWARE_LINK)).unwrap();
        }
        let stat = format!("  100 0 {sectors_read} 10   200 0 {sectors_written} 20 0 30 40\n");
        fs::write(folder.join(DISK_STAT), stat).unwrap();
    }

    fn interface(root: &Path, name: &str, hardware: bool, received: u64, sent: u64) {
        let folder = root.join(INTERFACES).join(name);
        fs::create_dir_all(folder.join("statistics")).unwrap();
        if hardware {
            fs::create_dir_all(folder.join(HARDWARE_LINK)).unwrap();
        }
        fs::write(folder.join(RECEIVED), format!("{received}\n")).unwrap();
        fs::write(folder.join(SENT), format!("{sent}\n")).unwrap();
    }

    #[test]
    fn only_hardware_disks_and_interfaces_count() {
        let root = machine("hardware");
        disk(&root, "nvme0n1", true, 10, 20);
        disk(&root, "zram0", false, 1000, 1000);
        disk(&root, "dm-0", false, 1000, 1000);
        interface(&root, "wlan0", true, 1000, 100);
        interface(&root, "lo", false, 50_000, 50_000);
        interface(&root, "wg0", false, 50_000, 50_000);
        let mut throughput = Throughput::open(&root);
        assert_eq!(throughput.rates(Duration::ZERO), None);
        disk(&root, "nvme0n1", true, 12, 24);
        disk(&root, "zram0", false, 9000, 9000);
        interface(&root, "wlan0", true, 3000, 600);
        interface(&root, "lo", false, 90_000, 90_000);
        let rates = throughput.rates(HALF_A_SECOND);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            rates,
            Some(Rates {
                disk_bytes_per_second: 6.0 * 512.0 * 2.0,
                network: Some(Traffic {
                    down_bytes_per_second: 4000.0,
                    up_bytes_per_second: 1000.0,
                }),
            })
        );
    }

    #[test]
    fn a_counter_that_went_backwards_moves_nothing() {
        let root = machine("backwards");
        disk(&root, "sda", true, 5000, 5000);
        interface(&root, "eth0", true, 9000, 9000);
        let mut throughput = Throughput::open(&root);
        assert_eq!(throughput.rates(Duration::ZERO), None);
        disk(&root, "sda", true, 10, 10);
        interface(&root, "eth0", true, 20, 9100);
        let rates = throughput.rates(HALF_A_SECOND);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            rates,
            Some(Rates {
                disk_bytes_per_second: 0.0,
                network: Some(Traffic {
                    down_bytes_per_second: 0.0,
                    up_bytes_per_second: 200.0,
                }),
            })
        );
    }

    #[test]
    fn a_machine_without_a_hardware_interface_has_no_network() {
        let root = machine("no-network");
        disk(&root, "nvme0n1", true, 0, 0);
        interface(&root, "lo", false, 10, 10);
        let mut throughput = Throughput::open(&root);
        assert_eq!(throughput.rates(Duration::ZERO), None);
        let rates = throughput.rates(HALF_A_SECOND);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(rates.unwrap().network, None);
    }
}
