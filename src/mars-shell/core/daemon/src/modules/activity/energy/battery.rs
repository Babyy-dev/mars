use std::path::Path;
use std::path::PathBuf;

use crate::util::battery;
use crate::util::battery::Batteries;
use crate::util::sysfs;

const POWER_SUPPLY: &str = "sys/class/power_supply";
const CHARGE_LIMIT: &str = "charge_control_end_threshold";
const JOULES_PER_MICROWATT_HOUR: f64 = 3.6e-3;
const PERCENT: f64 = 100.0;

pub(super) struct Battery {
    power_supplies: PathBuf,
}

pub(super) struct BatteryReading {
    pub(super) discharge_watts: Option<f64>,
    pub(super) charge_watts: Option<f64>,
    pub(super) remaining_joules: Option<f64>,
    pub(super) joules_to_full: Option<f64>,
}

impl Battery {
    pub(super) fn find(root: &Path) -> Option<Battery> {
        let power_supplies = root.join(POWER_SUPPLY);
        (!battery::system_battery_folders(&power_supplies).is_empty())
            .then_some(Battery { power_supplies })
    }

    pub(super) fn full_joules(&self) -> Option<f64> {
        joules(Batteries::read(&self.power_supplies)?.energy_gauge().full)
    }

    pub(super) fn read(&self) -> BatteryReading {
        let Some(batteries) = Batteries::read(&self.power_supplies) else {
            return BatteryReading {
                discharge_watts: None,
                charge_watts: None,
                remaining_joules: None,
                joules_to_full: None,
            };
        };
        let gauge = batteries.energy_gauge();
        let watts = batteries.watts();
        let remaining_joules = joules(gauge.now);
        let charging = batteries.status() == battery::CHARGING;
        BatteryReading {
            discharge_watts: (batteries.status() == battery::DISCHARGING).then_some(watts),
            charge_watts: charging.then_some(watts),
            joules_to_full: charging
                .then(|| {
                    let stops_at = joules(gauge.full)? * self.limit_percent() / PERCENT;
                    Some((stops_at - remaining_joules?).max(0.0))
                })
                .flatten(),
            remaining_joules,
        }
    }

    fn limit_percent(&self) -> f64 {
        battery::system_battery_folders(&self.power_supplies)
            .iter()
            .find_map(|folder| sysfs::int(&folder.join(CHARGE_LIMIT)))
            .map_or(PERCENT, |limit| limit as f64)
    }
}

fn joules(microwatt_hours: i64) -> Option<f64> {
    (microwatt_hours > 0).then_some(microwatt_hours as f64 * JOULES_PER_MICROWATT_HOUR)
}
