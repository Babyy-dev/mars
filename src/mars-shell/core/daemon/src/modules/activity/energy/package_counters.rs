use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::util::sysfs;

const PACKAGE_NAME_PREFIX: &str = "package";
const MMIO_CONTROL_SUFFIX: &str = "-mmio";
const RAPL_ZONE_MARK: &str = "rapl";
const MICROJOULES_PER_JOULE: f64 = 1_000_000.0;

#[derive(Clone, Copy)]
struct Counter {
    microjoules: u64,
    wraps_at: u64,
}

impl Counter {
    fn microjoules_since(self, earlier: Counter) -> u64 {
        if self.microjoules >= earlier.microjoules {
            self.microjoules - earlier.microjoules
        } else {
            self.microjoules + self.wraps_at.saturating_sub(earlier.microjoules)
        }
    }
}

struct Zone {
    id: String,
    name: String,
    counter: Counter,
}

impl Zone {
    fn is_package(&self) -> bool {
        self.name.starts_with(PACKAGE_NAME_PREFIX)
    }

    fn is_mmio(&self) -> bool {
        self.id
            .split(':')
            .next()
            .is_some_and(|control| control.ends_with(MMIO_CONTROL_SUFFIX))
    }

    fn from_published_line(line: &str) -> Option<Zone> {
        let mut fields = line.split_whitespace();
        let id = fields.next()?.to_owned();
        let name = fields.next()?.to_owned();
        let microjoules = fields.next()?.parse().ok()?;
        let wraps_at = fields.next()?.parse().ok()?;
        Some(Zone {
            id,
            name,
            counter: Counter {
                microjoules,
                wraps_at,
            },
        })
    }

    fn from_powercap(folder: &Path) -> Option<Zone> {
        let id = folder.file_name()?.to_str()?.to_owned();
        let name = sysfs::text(&folder.join("name"))?;
        let microjoules = u64::try_from(sysfs::int(&folder.join("energy_uj"))?).ok()?;
        let wraps_at = sysfs::int(&folder.join("max_energy_range_uj"))
            .and_then(|range| u64::try_from(range).ok())
            .unwrap_or(0);
        Some(Zone {
            id,
            name,
            counter: Counter {
                microjoules,
                wraps_at,
            },
        })
    }
}

#[derive(Default)]
pub(super) struct PackageCounters(HashMap<String, Counter>);

impl PackageCounters {
    pub(super) fn from_published(text: &str) -> PackageCounters {
        PackageCounters::from_zones(text.lines().filter_map(Zone::from_published_line).collect())
    }

    pub(super) fn from_powercap(powercap: &Path) -> PackageCounters {
        let Ok(entries) = fs::read_dir(powercap) else {
            return PackageCounters::default();
        };
        let zones = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(RAPL_ZONE_MARK))
            .filter_map(|entry| Zone::from_powercap(&entry.path()))
            .collect();
        PackageCounters::from_zones(zones)
    }

    fn from_zones(zones: Vec<Zone>) -> PackageCounters {
        let packages: Vec<Zone> = zones.into_iter().filter(Zone::is_package).collect();
        let msr_present = packages.iter().any(|zone| !zone.is_mmio());
        PackageCounters(
            packages
                .into_iter()
                .filter(|zone| !(msr_present && zone.is_mmio()))
                .map(|zone| (zone.id, zone.counter))
                .collect(),
        )
    }

    #[must_use]
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub(super) fn joules_since(&self, earlier: &PackageCounters) -> f64 {
        let microjoules: u64 = self
            .0
            .iter()
            .filter_map(|(id, now)| Some(now.microjoules_since(*earlier.0.get(id)?)))
            .sum();
        microjoules as f64 / MICROJOULES_PER_JOULE
    }
}
