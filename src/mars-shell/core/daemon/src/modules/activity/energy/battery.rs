use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::util::sysfs;

const POWER_SUPPLY: &str = "sys/class/power_supply";
const MICRO: f64 = 1e-6;
const SECONDS_PER_HOUR: f64 = 3600.0;
const PERCENT: f64 = 100.0;

pub(super) struct Battery {
    folder: PathBuf,
}

pub(super) struct BatteryReading {
    pub(super) discharge_watts: Option<f64>,
    pub(super) charge_watts: Option<f64>,
    pub(super) remaining_joules: Option<f64>,
    pub(super) joules_to_full: Option<f64>,
}

impl Battery {
    pub(super) fn find(root: &Path) -> Option<Battery> {
        let mut folders: Vec<PathBuf> = fs::read_dir(root.join(POWER_SUPPLY))
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|folder| powers_the_system(folder))
            .collect();
        folders.sort();
        folders.into_iter().next().map(|folder| Battery { folder })
    }

    pub(super) fn full_joules(&self) -> Option<f64> {
        self.joules("energy_full", "charge_full")
    }

    pub(super) fn read(&self) -> BatteryReading {
        let status = sysfs::text(&self.folder.join("status"));
        let flowing = |state: &str| status.as_deref() == Some(state);
        let remaining_joules = self.joules("energy_now", "charge_now");
        let charging = flowing("Charging");
        BatteryReading {
            discharge_watts: flowing("Discharging").then(|| self.draw_watts()).flatten(),
            charge_watts: charging.then(|| self.draw_watts()).flatten(),
            joules_to_full: charging
                .then(|| self.joules_to_full(remaining_joules?))
                .flatten(),
            remaining_joules,
        }
    }

    fn joules_to_full(&self, remaining_joules: f64) -> Option<f64> {
        let limit_percent = self
            .micro("charge_control_end_threshold")
            .unwrap_or(PERCENT);
        let stops_at = self.full_joules()? * limit_percent / PERCENT;
        Some((stops_at - remaining_joules).max(0.0))
    }

    fn draw_watts(&self) -> Option<f64> {
        if let Some(microwatts) = self.micro("power_now") {
            return Some(microwatts.abs() * MICRO);
        }
        let volts = self.micro("voltage_now")? * MICRO;
        let amps = self.micro("current_now")?.abs() * MICRO;
        Some(volts * amps)
    }

    fn joules(&self, energy_attribute: &str, charge_attribute: &str) -> Option<f64> {
        if let Some(microwatt_hours) = self.micro(energy_attribute) {
            return Some(microwatt_hours * MICRO * SECONDS_PER_HOUR);
        }
        let amp_hours = self.micro(charge_attribute)? * MICRO;
        let volts = self
            .micro("voltage_min_design")
            .or_else(|| self.micro("voltage_now"))?
            * MICRO;
        Some(amp_hours * volts * SECONDS_PER_HOUR)
    }

    fn micro(&self, attribute: &str) -> Option<f64> {
        sysfs::int(&self.folder.join(attribute)).map(|value| value as f64)
    }
}

fn powers_the_system(folder: &Path) -> bool {
    sysfs::text(&folder.join("type")).as_deref() == Some("Battery")
        && sysfs::text(&folder.join("scope")).as_deref() != Some("Device")
}
