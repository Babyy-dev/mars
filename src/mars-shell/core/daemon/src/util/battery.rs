use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use super::py;
use super::sysfs;

pub(crate) const POWER_SUPPLIES: &str = "/sys/class/power_supply";
pub(crate) const CHARGING: &str = "Charging";
pub(crate) const DISCHARGING: &str = "Discharging";
pub(crate) const NOT_CHARGING: &str = "Not charging";
pub(crate) const FULL: &str = "Full";
const UNKNOWN: &str = "Unknown";
const BATTERY: &str = "Battery";
const OF_A_DEVICE: &str = "Device";
const ABSENT: &str = "0";
const LEVEL_ATTRIBUTES: [&str; 3] = ["capacity", "charge_now", "energy_now"];
const ATTRIBUTE_FILES: [&str; 13] = [
    "status",
    "capacity",
    "charge_now",
    "charge_full",
    "charge_full_design",
    "current_now",
    "voltage_now",
    "cycle_count",
    "energy_now",
    "energy_full",
    "energy_full_design",
    "power_now",
    "voltage_min_design",
];
const UEVENT_PREFIX: &str = "POWER_SUPPLY_";
const MICRO: f64 = 1e6;
const PERCENT: i64 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Charge,
    Energy,
}

impl Unit {
    #[must_use]
    pub(crate) fn watts(self, rate: f64, microvolts: i64) -> f64 {
        match self {
            Unit::Charge => rate * microvolts as f64 / (MICRO * MICRO),
            Unit::Energy => rate / MICRO,
        }
    }

    #[must_use]
    pub(crate) fn hours_symbol(self) -> &'static str {
        match self {
            Unit::Charge => "Ah",
            Unit::Energy => "Wh",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gauge {
    pub unit: Unit,
    pub now: i64,
    pub full: i64,
    pub design: i64,
    pub rate: i64,
}

impl Gauge {
    #[must_use]
    pub(crate) fn health_percent(self) -> Option<i64> {
        (self.full != 0 && self.design != 0).then(|| {
            py::round(self.full.saturating_mul(PERCENT) as f64 / self.design as f64).min(PERCENT)
        })
    }

    fn percent(self) -> Option<i64> {
        (self.full > 0).then(|| {
            py::round(self.now.saturating_mul(PERCENT) as f64 / self.full as f64).clamp(0, PERCENT)
        })
    }

    fn in_energy(self, microvolts: i64) -> Gauge {
        let energy = |charge: i64| py::round(charge as f64 * microvolts as f64 / MICRO);
        match self.unit {
            Unit::Energy => self,
            Unit::Charge => Gauge {
                unit: Unit::Energy,
                now: energy(self.now),
                full: energy(self.full),
                design: energy(self.design),
                rate: energy(self.rate),
            },
        }
    }

    fn plus(self, other: Gauge) -> Gauge {
        Gauge {
            unit: self.unit,
            now: self.now.saturating_add(other.now),
            full: self.full.saturating_add(other.full),
            design: self.design.saturating_add(other.design),
            rate: self.rate.saturating_add(other.rate),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Battery {
    attributes: HashMap<String, String>,
}

impl Battery {
    fn read(folder: &Path) -> Option<Battery> {
        let mut attributes = uevent_attributes(folder);
        if !reports_a_level(&attributes) {
            attributes = attribute_files(folder);
        }
        let present = attributes.get("present").map(String::as_str) != Some(ABSENT);
        (present && reports_a_level(&attributes)).then_some(Battery { attributes })
    }

    #[must_use]
    pub(crate) fn text(&self, attribute: &str) -> Option<&str> {
        self.attributes.get(attribute).map(String::as_str)
    }

    #[must_use]
    pub(crate) fn number(&self, attribute: &str) -> Option<i64> {
        py::int(self.text(attribute)?)
    }

    fn amount(&self, attribute: &str) -> i64 {
        self.number(attribute).unwrap_or(0)
    }

    #[must_use]
    pub(crate) fn gauge(&self) -> Gauge {
        let (microamps, microvolts) = (self.number("current_now"), self.amount("voltage_now"));
        let microwatts = self.number("power_now");
        if self.text("energy_now").is_some() || self.text("energy_full").is_some() {
            return Gauge {
                unit: Unit::Energy,
                now: self.amount("energy_now"),
                full: self.amount("energy_full"),
                design: self.amount("energy_full_design"),
                rate: microwatts
                    .or_else(|| Some(power_of(microamps?, microvolts)))
                    .unwrap_or(0)
                    .saturating_abs(),
            };
        }
        Gauge {
            unit: Unit::Charge,
            now: self.amount("charge_now"),
            full: self.amount("charge_full"),
            design: self.amount("charge_full_design"),
            rate: microamps
                .or_else(|| current_of(microwatts?, microvolts))
                .unwrap_or(0)
                .saturating_abs(),
        }
    }

    fn energy_gauge(&self) -> Gauge {
        let microvolts = self
            .number("voltage_min_design")
            .filter(|microvolts| *microvolts > 0)
            .unwrap_or_else(|| self.amount("voltage_now"));
        self.gauge().in_energy(microvolts)
    }

    fn percent(&self) -> i64 {
        match self.text("capacity") {
            Some(capacity) => py::int(capacity).unwrap_or(0),
            None => self.gauge().percent().unwrap_or(0),
        }
    }

    fn status(&self) -> &str {
        self.text("status").unwrap_or(UNKNOWN)
    }

    #[must_use]
    pub(crate) fn cycles(&self) -> Option<i64> {
        self.number("cycle_count").filter(|cycles| *cycles > 0)
    }
}

#[derive(Debug)]
pub(crate) struct Batteries(Vec<Battery>);

impl Batteries {
    #[must_use]
    pub(crate) fn read(power_supplies: &Path) -> Option<Batteries> {
        let batteries: Vec<Battery> = system_battery_folders(power_supplies)
            .iter()
            .filter_map(|folder| Battery::read(folder))
            .collect();
        (!batteries.is_empty()).then_some(Batteries(batteries))
    }

    #[must_use]
    pub(crate) fn each(&self) -> &[Battery] {
        &self.0
    }

    fn first(&self) -> &Battery {
        self.0.first().expect("batteries are never an empty list")
    }

    #[must_use]
    pub(crate) fn gauge(&self) -> Gauge {
        match self.0.as_slice() {
            [only] => only.gauge(),
            _ => self.energy_gauge(),
        }
    }

    #[must_use]
    pub(crate) fn energy_gauge(&self) -> Gauge {
        self.0
            .iter()
            .map(Battery::energy_gauge)
            .reduce(Gauge::plus)
            .expect("batteries are never an empty list")
    }

    #[must_use]
    pub(crate) fn percent(&self) -> i64 {
        if let [only] = self.0.as_slice() {
            return only.percent();
        }
        let every_battery_is_gauged = self.0.iter().all(|battery| battery.energy_gauge().full > 0);
        let together = self.energy_gauge().percent();
        if let Some(percent) = together.filter(|_| every_battery_is_gauged) {
            return percent;
        }
        let sum: i64 = self.0.iter().map(Battery::percent).sum();
        py::round(sum as f64 / self.0.len() as f64)
    }

    #[must_use]
    pub(crate) fn status(&self) -> &str {
        let any = |status: &str| self.0.iter().any(|battery| battery.status() == status);
        if let Some(flowing) = [CHARGING, DISCHARGING].into_iter().find(|s| any(s)) {
            return flowing;
        }
        if self.0.iter().all(|battery| battery.status() == FULL) {
            return FULL;
        }
        if any(NOT_CHARGING) {
            return NOT_CHARGING;
        }
        self.first().status()
    }

    #[must_use]
    pub(crate) fn microvolts(&self) -> i64 {
        self.first().amount("voltage_now")
    }

    #[must_use]
    pub(crate) fn watts(&self) -> f64 {
        self.0
            .iter()
            .map(|battery| {
                let gauge = battery.gauge();
                gauge
                    .unit
                    .watts(gauge.rate as f64, battery.amount("voltage_now"))
            })
            .sum()
    }

    #[must_use]
    pub(crate) fn most_cycles(&self) -> Option<i64> {
        self.0.iter().filter_map(Battery::cycles).max()
    }
}

#[must_use]
pub(crate) fn system_battery_folders(power_supplies: &Path) -> Vec<PathBuf> {
    let Ok(supplies) = fs::read_dir(power_supplies) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = supplies
        .flatten()
        .map(|supply| supply.path())
        .filter(|folder| powers_the_system(folder))
        .collect();
    folders.sort();
    folders
}

fn powers_the_system(folder: &Path) -> bool {
    let is = |attribute: &str, value: &str| {
        sysfs::text(&folder.join(attribute)).is_some_and(|text| text.eq_ignore_ascii_case(value))
    };
    is("type", BATTERY)
        && !is("scope", OF_A_DEVICE)
        && LEVEL_ATTRIBUTES
            .iter()
            .any(|level| folder.join(level).exists())
}

fn power_of(microamps: i64, microvolts: i64) -> i64 {
    py::round(microamps as f64 * microvolts as f64 / MICRO)
}

fn current_of(microwatts: i64, microvolts: i64) -> Option<i64> {
    (microvolts > 0).then(|| py::round(microwatts as f64 * MICRO / microvolts as f64))
}

fn reports_a_level(attributes: &HashMap<String, String>) -> bool {
    LEVEL_ATTRIBUTES
        .iter()
        .any(|level| attributes.contains_key(*level))
}

fn uevent_attributes(folder: &Path) -> HashMap<String, String> {
    let uevent = sysfs::text(&folder.join("uevent")).unwrap_or_default();
    py::splitlines(&uevent)
        .into_iter()
        .map(|line| {
            let (key, value) = line.split_once('=').unwrap_or((line, ""));
            (
                key.strip_prefix(UEVENT_PREFIX)
                    .unwrap_or(key)
                    .to_lowercase(),
                value.to_string(),
            )
        })
        .collect()
}

fn attribute_files(folder: &Path) -> HashMap<String, String> {
    ATTRIBUTE_FILES
        .iter()
        .filter_map(|name| Some(((*name).to_string(), sysfs::text(&folder.join(name))?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process;

    use super::*;

    struct Machine(PathBuf);

    impl Machine {
        fn new(tag: &str) -> Machine {
            let folder = env::temp_dir().join(format!("mars-battery-{tag}-{}", process::id()));
            fs::remove_dir_all(&folder).unwrap_or_default();
            fs::create_dir_all(&folder).unwrap();
            Machine(folder)
        }

        fn with(self, supply: &str, kind: &str, uevent: &[(&str, &str)]) -> Machine {
            let folder = self.0.join(supply);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("type"), format!("{kind}\n")).unwrap();
            let lines: Vec<String> = uevent
                .iter()
                .map(|(attribute, value)| {
                    fs::write(folder.join(attribute), format!("{value}\n")).unwrap();
                    format!("POWER_SUPPLY_{}={value}\n", attribute.to_uppercase())
                })
                .collect();
            fs::write(folder.join("uevent"), lines.concat()).unwrap();
            self
        }

        fn batteries(&self) -> Option<Batteries> {
            Batteries::read(&self.0)
        }
    }

    impl Drop for Machine {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap_or_default();
        }
    }

    const WATT_HOUR_BATTERY: [(&str, &str); 7] = [
        ("status", "Discharging"),
        ("capacity", "60"),
        ("energy_now", "30000000"),
        ("energy_full", "50000000"),
        ("energy_full_design", "57000000"),
        ("power_now", "-8500000"),
        ("cycle_count", "212"),
    ];

    #[test]
    fn a_battery_that_counts_in_watt_hours_is_read_in_watt_hours() {
        let machine = Machine::new("energy").with("BAT0", "Battery", &WATT_HOUR_BATTERY);
        let batteries = machine.batteries().unwrap();
        let gauge = batteries.gauge();
        assert_eq!(
            (gauge.unit, gauge.now, gauge.full, gauge.rate),
            (Unit::Energy, 30_000_000, 50_000_000, 8_500_000)
        );
        assert_eq!(gauge.health_percent(), Some(88));
        assert!((batteries.watts() - 8.5).abs() < 1e-9);
        assert_eq!(batteries.most_cycles(), Some(212));
    }

    #[test]
    fn a_battery_is_known_by_its_type_whatever_its_name() {
        let machine = Machine::new("name").with(
            "CMB0",
            "Battery",
            &[
                ("status", "Charging"),
                ("capacity", "41"),
                ("charge_now", "1640000"),
                ("charge_full", "4000000"),
                ("charge_full_design", "4000000"),
                ("current_now", "1500000"),
                ("voltage_now", "12000000"),
            ],
        );
        let batteries = machine.batteries().unwrap();
        assert_eq!((batteries.percent(), batteries.status()), (41, CHARGING));
        assert_eq!(batteries.gauge().unit, Unit::Charge);
        assert!((batteries.watts() - 18.0).abs() < 1e-9);
    }

    #[test]
    fn a_mouse_and_a_charger_are_not_the_machines_battery() {
        let machine = Machine::new("peripheral")
            .with(
                "hidpp_battery_0",
                "Battery",
                &[
                    ("scope", "Device"),
                    ("capacity", "55"),
                    ("status", "Discharging"),
                ],
            )
            .with("ADP1", "Mains", &[("online", "1")]);
        assert!(machine.batteries().is_none());
        assert!(system_battery_folders(&machine.0).is_empty());
    }

    #[test]
    fn an_empty_battery_bay_is_no_battery() {
        let machine = Machine::new("absent").with(
            "BAT1",
            "Battery",
            &[("present", "0"), ("capacity", "0"), ("status", "Unknown")],
        );
        assert!(machine.batteries().is_none());
    }

    #[test]
    fn two_batteries_add_up_in_watt_hours() {
        let machine = Machine::new("two")
            .with("BAT0", "Battery", &WATT_HOUR_BATTERY)
            .with(
                "BAT1",
                "Battery",
                &[
                    ("status", "Unknown"),
                    ("capacity", "100"),
                    ("energy_now", "20000000"),
                    ("energy_full", "20000000"),
                    ("energy_full_design", "24000000"),
                    ("power_now", "0"),
                    ("cycle_count", "0"),
                ],
            );
        let batteries = machine.batteries().unwrap();
        let gauge = batteries.gauge();
        assert_eq!(
            (gauge.now, gauge.full, gauge.design, gauge.rate),
            (50_000_000, 70_000_000, 81_000_000, 8_500_000)
        );
        assert_eq!((batteries.percent(), batteries.status()), (71, DISCHARGING));
        assert_eq!(batteries.most_cycles(), Some(212));
        let cycles: Vec<Option<i64>> = batteries.each().iter().map(Battery::cycles).collect();
        assert_eq!(cycles, [Some(212), None]);
    }

    #[test]
    fn batteries_counting_in_amp_hours_are_added_as_energy() {
        let amp_hour_battery = |microvolts: &'static str| {
            [
                ("status", "Discharging"),
                ("capacity", "50"),
                ("charge_now", "1000000"),
                ("charge_full", "2000000"),
                ("charge_full_design", "2000000"),
                ("current_now", "-500000"),
                ("voltage_now", "11000000"),
                ("voltage_min_design", microvolts),
            ]
        };
        let machine = Machine::new("volts")
            .with("BAT0", "Battery", &amp_hour_battery("10000000"))
            .with("BAT1", "Battery", &amp_hour_battery("20000000"));
        let gauge = machine.batteries().unwrap().gauge();
        assert_eq!(
            (gauge.unit, gauge.now, gauge.full, gauge.rate),
            (Unit::Energy, 30_000_000, 60_000_000, 15_000_000)
        );
    }

    #[test]
    fn health_stops_at_a_hundred_and_an_uncounted_cycle_is_unknown() {
        let machine = Machine::new("wear").with(
            "BAT0",
            "Battery",
            &[
                ("capacity", "90"),
                ("energy_now", "45000000"),
                ("energy_full", "51000000"),
                ("energy_full_design", "50000000"),
                ("cycle_count", "-1"),
            ],
        );
        let batteries = machine.batteries().unwrap();
        assert_eq!(batteries.gauge().health_percent(), Some(100));
        assert_eq!(batteries.most_cycles(), None);
    }

    #[test]
    fn a_battery_without_a_percent_gets_one_from_its_gauge() {
        let machine = Machine::new("percent").with(
            "BAT0",
            "Battery",
            &[
                ("status", "Discharging"),
                ("energy_now", "12500000"),
                ("energy_full", "50000000"),
            ],
        );
        assert_eq!(machine.batteries().unwrap().percent(), 25);
    }

    #[test]
    fn a_watt_hour_battery_with_only_a_current_still_has_a_rate() {
        let machine = Machine::new("rate").with(
            "BAT0",
            "Battery",
            &[
                ("capacity", "50"),
                ("energy_now", "25000000"),
                ("energy_full", "50000000"),
                ("current_now", "-1000000"),
                ("voltage_now", "12000000"),
            ],
        );
        assert_eq!(machine.batteries().unwrap().gauge().rate, 12_000_000);
    }
}
