use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use serde_json::{Map, Value};

use super::info::{
    self, CHARGE_TYPE_CUSTOM, ChargeTypes, FIRMWARE_SWITCHES, FULL, FirmwareSwitch, Limit,
    PoweredBy, SwitchFile,
};
use super::profile::ProfileWatch;
use crate::util::battery;
use crate::util::battery::Batteries;
use crate::util::cpu_sensor;
use crate::util::package_energy;
use crate::util::package_energy::PackageReading;
use crate::util::process_name;
use crate::util::py;
use crate::util::sysfs;
use crate::util::system_root;
use crate::util::xdg;

pub(super) const ROOT_SOCKET: &str = "run/mars/power.sock";
pub(super) const PROFILE: &str = "sys/firmware/acpi/platform_profile";
const PROFILE_CHOICES: &str = "sys/firmware/acpi/platform_profile_choices";
const CPU_MODE: &str = "power-mode";
const CPUS: &str = "sys/devices/system/cpu";
const ENERGY_PREFERENCE: &str = "cpufreq/energy_performance_preference";
const ENERGY_PREFERENCES_OFFERED: &str = "energy_performance_available_preferences";
const POWER_SUPPLY: &str = "sys/class/power_supply";
const CHARGE_LIMIT: &str = "charge_control_end_threshold";
pub(super) const CHARGE_START: &str = "charge_control_start_threshold";
pub(super) const CHARGE_TYPES: &str = "charge_types";
const FIRMWARE: &str = "sys/class/firmware-attributes/samsung-galaxybook/attributes";
const TYPEC: &str = "sys/class/typec";
const LOADAVG: &str = "proc/loadavg";
const INTEL_DEEP_SLEEP_MICROSECONDS: &str =
    "sys/devices/system/cpu/cpuidle/low_power_idle_system_residency_us";
const AMD_DEEP_SLEEP_MICROSECONDS: &str = "sys/power/suspend_stats/total_hw_sleep";
const AMD_SLEEP_DRIVER: &str = "sys/bus/platform/drivers/amd_pmc";
const DRIVER_MODULE_LINK: &str = "module";
const SLEEP_STATES: &str = "sys/power/mem_sleep";
const SUSPEND_TO_RAM_CHOSEN: &str = "[deep]";
const PROCESSES: &str = "proc";
pub(super) const SLEEP_LOG_FOLDER: &str = "run/mars";
pub(super) const SLEEP_LOG_FILE: &str = "sleep-kernel-log";
const MICROSECONDS_PER_SECOND: f64 = 1e6;
const PYTHON_INDENT: &[u8] = b"  ";

const UCSI_SUPPLY_PREFIX: &str = "ucsi-source-psy-";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Charger {
    pub power_delivery: bool,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SwitchState {
    pub id: &'static str,
    pub on: bool,
}

#[derive(Clone, Debug)]
pub(super) enum ModeSource {
    Firmware,
    CpuPreference(CpuModes),
    Absent,
}

#[derive(Clone, Debug)]
pub(super) struct CpuModes {
    pub choices: Vec<String>,
    first_preference: PathBuf,
}

#[derive(Clone, Debug)]
pub(super) struct Sys {
    pub root: PathBuf,
    pub state_dir: PathBuf,
    core_dir: PathBuf,
    pub modes: ModeSource,
}

fn non_empty_env(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn default_state_dir() -> PathBuf {
    xdg::state().join("mars")
}

impl Sys {
    #[must_use]
    pub(super) fn from_env(core_dir: PathBuf) -> Sys {
        Sys::new(
            system_root(),
            non_empty_env("MARS_POWER_STATE_DIR").unwrap_or_else(default_state_dir),
            core_dir,
        )
    }

    #[must_use]
    pub(super) fn new(root: PathBuf, state_dir: PathBuf, core_dir: PathBuf) -> Sys {
        let modes = if root.join(PROFILE).exists() {
            ModeSource::Firmware
        } else {
            cpu_modes(&root).map_or(ModeSource::Absent, ModeSource::CpuPreference)
        };
        Sys {
            root,
            state_dir,
            core_dir,
            modes,
        }
    }

    #[must_use]
    pub(super) fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    #[must_use]
    pub(super) fn state_file(&self, name: &str) -> PathBuf {
        self.state_dir.join(name)
    }
}

#[must_use]
pub(super) fn num(path: &Path, default: i64) -> i64 {
    sysfs::int(path).unwrap_or(default)
}

#[must_use]
fn limit_at(limit: &Path) -> Option<i64> {
    let custom_unused = sysfs::text(&limit.with_file_name(CHARGE_TYPES)).is_some_and(|types| {
        let types = ChargeTypes(&types);
        types.lists(CHARGE_TYPE_CUSTOM) && types.active() != Some(CHARGE_TYPE_CUSTOM)
    });
    if custom_unused {
        return Some(FULL);
    }
    sysfs::int(limit)
}

fn entries_in_kernel_order(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(listing) = fs::read_dir(dir) else {
        return Vec::new();
    };
    listing
        .flatten()
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
        .collect()
}

pub(super) fn energy_preference_files(root: &Path) -> impl Iterator<Item = PathBuf> {
    entries_in_kernel_order(&root.join(CPUS))
        .into_iter()
        .filter(|(name, _)| is_cpu_directory(name))
        .map(|(_, cpu)| cpu.join(ENERGY_PREFERENCE))
        .filter(|file| file.exists())
}

fn cpu_modes(root: &Path) -> Option<CpuModes> {
    let first_preference = energy_preference_files(root).next()?;
    let offered = sysfs::text(&first_preference.with_file_name(ENERGY_PREFERENCES_OFFERED))
        .unwrap_or_default();
    let choices: Vec<String> = info::modes_without_firmware(&py::split(&offered))
        .map(|mode| mode.profile.to_string())
        .collect();
    (!choices.is_empty()).then_some(CpuModes {
        choices,
        first_preference,
    })
}

pub(super) fn replace_file(file: &Path, text: &str) -> io::Result<()> {
    let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    fs::create_dir_all(folder)?;
    let draft = folder.join(format!(".{}.{}", name.to_string_lossy(), process::id()));
    fs::write(&draft, text)?;
    fs::rename(draft, file)
}

fn is_cpu_directory(name: &str) -> bool {
    name.strip_prefix("cpu")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

fn is_glob_visible(name: &str) -> bool {
    !name.starts_with('.')
}

fn typec_port_number(name: &str) -> Option<u32> {
    let digit = name.strip_prefix("port")?;
    let [digit] = digit.as_bytes() else {
        return None;
    };
    digit.is_ascii_digit().then(|| u32::from(digit - b'0'))
}

fn charger_kind(operation_mode: &str) -> &'static str {
    match operation_mode {
        "usb_power_delivery" => "USB-C PD",
        "3.0A" => "USB-C, 15 W",
        "1.5A" => "USB-C, 7.5 W",
        _ => "USB-C, 5 V",
    }
}

impl Sys {
    #[must_use]
    pub(super) fn batteries(&self) -> Option<Batteries> {
        Batteries::read(&self.path(POWER_SUPPLY))
    }

    #[must_use]
    pub(super) fn limit_paths(&self) -> Vec<PathBuf> {
        battery::system_battery_folders(&self.path(POWER_SUPPLY))
            .into_iter()
            .map(|battery| battery.join(CHARGE_LIMIT))
            .filter(|limit| limit.exists())
            .collect()
    }

    #[must_use]
    pub(super) fn limit_path(&self) -> Option<PathBuf> {
        self.limit_paths().into_iter().next()
    }

    #[must_use]
    pub(super) fn limit_in_effect(&self) -> Option<i64> {
        let mut limits = self.limit_paths().into_iter().map(|limit| limit_at(&limit));
        let first = limits.next()??;
        limits.all(|limit| limit == Some(first)).then_some(first)
    }

    #[must_use]
    pub(super) fn on_ac(&self) -> bool {
        entries_in_kernel_order(&self.path(POWER_SUPPLY))
            .iter()
            .any(|(_, p)| {
                sysfs::text(&p.join("type")).as_deref() == Some("Mains")
                    && sysfs::text(&p.join("online")).as_deref() == Some("1")
            })
    }

    #[must_use]
    pub(super) fn powered_by(&self) -> PoweredBy {
        PoweredBy::from_on_ac(self.on_ac())
    }

    fn mode_record(&self) -> Option<PathBuf> {
        match self.modes {
            ModeSource::Firmware => Some(self.path(PROFILE)),
            ModeSource::CpuPreference(_) => Some(self.kept_mode_file()),
            ModeSource::Absent => None,
        }
    }

    #[must_use]
    pub(super) fn kept_mode_file(&self) -> PathBuf {
        self.core_dir.join(CPU_MODE)
    }

    pub(super) fn mode_watch(&self) -> io::Result<Option<ProfileWatch>> {
        match self.modes {
            ModeSource::Firmware => ProfileWatch::open(&self.path(PROFILE)).map(Some),
            ModeSource::CpuPreference(_) => {
                ProfileWatch::of_kept_file(self.core_dir.clone(), CPU_MODE).map(Some)
            }
            ModeSource::Absent => Ok(None),
        }
    }

    #[must_use]
    pub(super) fn profile(&self) -> String {
        self.mode_record()
            .and_then(|record| sysfs::text(&record))
            .unwrap_or_default()
    }

    #[must_use]
    pub(super) fn profile_choices(&self) -> Vec<String> {
        match &self.modes {
            ModeSource::Firmware => {
                py::split(&sysfs::text(&self.path(PROFILE_CHOICES)).unwrap_or_default())
                    .into_iter()
                    .filter(|p| info::mode(p).is_some())
                    .map(String::from)
                    .collect()
            }
            ModeSource::CpuPreference(cpu) => cpu.choices.clone(),
            ModeSource::Absent => Vec::new(),
        }
    }

    #[must_use]
    pub(super) fn profile_writable(&self) -> bool {
        let asked = match &self.modes {
            ModeSource::Firmware => {
                let socket = self.path(ROOT_SOCKET);
                Some(if socket.exists() {
                    socket
                } else {
                    self.path(PROFILE)
                })
            }
            ModeSource::CpuPreference(cpu) => Some(cpu.first_preference.clone()),
            ModeSource::Absent => None,
        };
        asked.is_some_and(|asked| rustix::fs::access(asked, rustix::fs::Access::WRITE_OK).is_ok())
    }

    #[must_use]
    pub(super) fn charger(&self) -> Option<Charger> {
        let typec = self.path(TYPEC);
        let mut ports: Vec<(String, u32, PathBuf)> = entries_in_kernel_order(&typec)
            .into_iter()
            .filter_map(|(name, path)| Some((typec_port_number(&name)?, name, path)))
            .map(|(number, name, path)| (name, number, path))
            .collect();
        ports.sort();
        let sinking = ports.into_iter().find(|(name, _, port)| {
            sysfs::text(&port.join("power_role"))
                .unwrap_or_default()
                .contains("[sink]")
                && typec.join(format!("{name}-partner")).exists()
        });
        let Some((_, number, port)) = sinking else {
            return self.on_ac().then(|| Charger {
                power_delivery: true,
                label: "Adapter".to_string(),
            });
        };
        let mode = sysfs::text(&port.join("power_operation_mode")).unwrap_or_default();
        let power_delivery = mode == "usb_power_delivery";
        let kind = charger_kind(&mode);
        let amps = self.ucsi_supply_amps(number + 1);
        let label = if power_delivery && amps != 0.0 {
            format!("{kind} · {} A", py::g(amps))
        } else {
            kind.to_string()
        };
        Some(Charger {
            power_delivery,
            label,
        })
    }

    fn ucsi_supply_amps(&self, supply_index: u32) -> f64 {
        let suffix = format!(":{supply_index:03}");
        let supply = entries_in_kernel_order(&self.path(POWER_SUPPLY))
            .into_iter()
            .find(|(n, _)| {
                is_glob_visible(n)
                    && n.starts_with(UCSI_SUPPLY_PREFIX)
                    && n.len() >= UCSI_SUPPLY_PREFIX.len() + suffix.len()
                    && n.ends_with(&suffix)
            });
        supply.map_or(0.0, |(_, p)| num(&p.join("current_now"), 0) as f64 / 1e6)
    }

    #[must_use]
    pub(super) fn cpu_temp(&self) -> Option<f64> {
        cpu_sensor::cpu_celsius(&self.root)
    }

    #[must_use]
    pub(super) fn firmware_switches(&self) -> Vec<SwitchState> {
        FIRMWARE_SWITCHES
            .iter()
            .filter_map(|switch| {
                let (_, content) = self.switch_file(switch)?;
                Some(SwitchState {
                    id: switch.id,
                    on: switch.file.is_on(&content),
                })
            })
            .collect()
    }

    #[must_use]
    pub(super) fn switch_file(&self, switch: &FirmwareSwitch) -> Option<(PathBuf, String)> {
        let file = match switch.file {
            SwitchFile::GalaxyBookAttribute => {
                self.path(FIRMWARE).join(switch.id).join("current_value")
            }
            SwitchFile::BatteryChargeTypes => {
                let battery = battery::system_battery_folders(&self.path(POWER_SUPPLY))
                    .into_iter()
                    .next()?;
                if battery.join(CHARGE_LIMIT).exists() {
                    return None;
                }
                battery.join(CHARGE_TYPES)
            }
        };
        let content = sysfs::text(&file)?;
        switch
            .file
            .can_be_switched(&content)
            .then_some((file, content))
    }

    #[must_use]
    pub(super) fn package_energy(&self) -> Option<PackageReading> {
        package_energy::read_once(&self.root)
    }

    #[must_use]
    pub(super) fn deep_sleep_seconds(&self) -> Option<f64> {
        let suspends_to_ram = sysfs::text(&self.path(SLEEP_STATES))
            .is_some_and(|states| states.contains(SUSPEND_TO_RAM_CHOSEN));
        if suspends_to_ram {
            return None;
        }
        let intel = self.path(INTEL_DEEP_SLEEP_MICROSECONDS);
        let counter = if intel.exists() {
            intel
        } else if self.amd_sleep_driver_runs() {
            self.path(AMD_DEEP_SLEEP_MICROSECONDS)
        } else {
            return None;
        };
        sysfs::int(&counter)
            .filter(|microseconds| *microseconds >= 0)
            .map(|microseconds| microseconds as f64 / MICROSECONDS_PER_SECOND)
    }

    fn amd_sleep_driver_runs(&self) -> bool {
        let Ok(bound) = fs::read_dir(self.path(AMD_SLEEP_DRIVER)) else {
            return false;
        };
        bound.flatten().any(|entry| {
            entry.file_name() != DRIVER_MODULE_LINK
                && entry.file_type().is_ok_and(|kind| kind.is_symlink())
        })
    }

    #[must_use]
    pub(super) fn process_name(&self, process: u32) -> Option<String> {
        Some(process_name::process_name(&self.path(PROCESSES), process))
            .filter(|name| !name.is_empty())
    }

    #[must_use]
    pub(super) fn sleep_kernel_log(&self) -> Option<String> {
        fs::read_to_string(self.path(SLEEP_LOG_FOLDER).join(SLEEP_LOG_FILE)).ok()
    }

    #[must_use]
    pub(super) fn load(&self) -> Option<f64> {
        sysfs::text(&self.path(LOADAVG))
            .unwrap_or_default()
            .split(' ')
            .next()
            .and_then(|w| w.parse().ok())
    }

    pub(super) fn save_state(&self, changes: Vec<(&str, Value)>) -> io::Result<()> {
        fs::create_dir_all(&self.state_dir)?;
        let lock = fs::File::create(self.state_file("power.lock"))?;
        rustix::fs::flock(&lock, rustix::fs::FlockOperation::LockExclusive)?;
        let mut state = self.load_state();
        for (key, value) in changes {
            state.insert(key.to_string(), value);
        }
        state.retain(|_, v| !v.is_null());
        let text = format!("{}\n", py::dumps(&Value::Object(state), PYTHON_INDENT));
        replace_file(&self.state_file("power.json"), &text)
    }

    #[must_use]
    pub(super) fn load_state(&self) -> Map<String, Value> {
        fs::read_to_string(self.state_file("power.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| match v {
                Value::Object(m) => Some(m),
                _ => None,
            })
            .unwrap_or_default()
    }

    #[must_use]
    pub(super) fn load_jsonl(&self, name: &str) -> Vec<Value> {
        let Ok(text) = fs::read_to_string(self.state_file(name)) else {
            return Vec::new();
        };
        py::splitlines(&text)
            .into_iter()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    #[must_use]
    pub(super) fn load_history(&self, span: Duration, now: f64) -> Vec<Value> {
        let cutoff = now - span.as_secs_f64();
        self.load_jsonl("power-history.jsonl")
            .into_iter()
            .filter(|s| {
                s.is_object()
                    && s.get("t")
                        .map_or(Some(0.0), Value::as_f64)
                        .is_some_and(|t| t >= cutoff)
            })
            .collect()
    }

    #[must_use]
    pub(super) fn saved_limit(&self, state: &Map<String, Value>) -> Limit {
        if let Some(Value::Number(n)) = state.get("charge_limit")
            && n.as_f64() != Some(0.0)
        {
            return match n.as_i64() {
                Some(i) => Limit::Int(i),
                None => Limit::Float(n.as_f64().unwrap_or(0.0)),
            };
        }
        match self.limit_in_effect().unwrap_or(0) {
            0 => Limit::Int(FULL),
            firmware_limit => Limit::Int(firmware_limit),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::modules::power::info::Eta;
    use crate::modules::power::info::Info;
    use crate::modules::power::info::ReadTime;
    use crate::modules::power::view;

    const HOUR_OF_DEEP_SLEEP: &str = "3600000000\n";

    struct Tree(PathBuf);

    impl Tree {
        fn new(tag: &str) -> Tree {
            let root = env::temp_dir().join(format!("mars-core-deep-{tag}-{}", process::id()));
            fs::remove_dir_all(&root).unwrap_or_default();
            Tree(root)
        }

        fn with(self, file: &str, text: &str) -> Tree {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
            self
        }

        fn with_link(self, link: &str, target: &str) -> Tree {
            let path = self.0.join(link);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            symlink(target, path).unwrap();
            self
        }

        fn with_amd_sleep_driver_running(self) -> Tree {
            let driver = self.0.join(AMD_SLEEP_DRIVER);
            fs::create_dir_all(&driver).unwrap();
            symlink(
                "../../../../devices/platform/AMDI0005:00",
                driver.join("AMDI0005:00"),
            )
            .unwrap();
            self
        }

        fn deep_sleep_seconds(&self) -> Option<f64> {
            Sys::new(self.0.clone(), self.0.clone(), self.0.clone()).deep_sleep_seconds()
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap_or_default();
        }
    }

    #[test]
    fn the_kernels_sleep_total_counts_only_while_amds_driver_feeds_it() {
        let unfed = Tree::new("unfed").with(AMD_DEEP_SLEEP_MICROSECONDS, HOUR_OF_DEEP_SLEEP);
        assert_eq!(unfed.deep_sleep_seconds(), None);
        let loaded_but_unbound = Tree::new("unbound")
            .with(AMD_DEEP_SLEEP_MICROSECONDS, HOUR_OF_DEEP_SLEEP)
            .with("sys/bus/platform/drivers/amd_pmc/bind", "")
            .with_link(
                "sys/bus/platform/drivers/amd_pmc/module",
                "../../../../module/amd_pmc",
            );
        assert_eq!(loaded_but_unbound.deep_sleep_seconds(), None);
        let fed = Tree::new("fed")
            .with(AMD_DEEP_SLEEP_MICROSECONDS, HOUR_OF_DEEP_SLEEP)
            .with_amd_sleep_driver_running();
        assert_eq!(fed.deep_sleep_seconds(), Some(3600.0));
    }

    #[test]
    fn intels_counter_wins_over_the_kernels_sleep_total() {
        let both = Tree::new("both")
            .with(INTEL_DEEP_SLEEP_MICROSECONDS, "7200000000\n")
            .with(AMD_DEEP_SLEEP_MICROSECONDS, HOUR_OF_DEEP_SLEEP)
            .with_amd_sleep_driver_running();
        assert_eq!(both.deep_sleep_seconds(), Some(7200.0));
    }

    #[test]
    fn a_machine_that_suspends_to_ram_has_no_deep_sleep_counter() {
        let suspends_to_ram = Tree::new("s3")
            .with(INTEL_DEEP_SLEEP_MICROSECONDS, HOUR_OF_DEEP_SLEEP)
            .with(SLEEP_STATES, "s2idle [deep]\n");
        assert_eq!(suspends_to_ram.deep_sleep_seconds(), None);
        let idles = Tree::new("s2idle")
            .with(INTEL_DEEP_SLEEP_MICROSECONDS, HOUR_OF_DEEP_SLEEP)
            .with(SLEEP_STATES, "[s2idle] deep\n");
        assert_eq!(idles.deep_sleep_seconds(), Some(3600.0));
    }

    const WATT_HOUR_BATTERY: &str = "POWER_SUPPLY_STATUS=Discharging\nPOWER_SUPPLY_CAPACITY=60\n\
        POWER_SUPPLY_ENERGY_NOW=30000000\nPOWER_SUPPLY_ENERGY_FULL=50000000\n\
        POWER_SUPPLY_ENERGY_FULL_DESIGN=57000000\nPOWER_SUPPLY_POWER_NOW=10000000\n\
        POWER_SUPPLY_CYCLE_COUNT=212\n";
    const SECOND_WATT_HOUR_BATTERY: &str = "POWER_SUPPLY_STATUS=Unknown\nPOWER_SUPPLY_CAPACITY=100\n\
        POWER_SUPPLY_ENERGY_NOW=20000000\nPOWER_SUPPLY_ENERGY_FULL=20000000\n\
        POWER_SUPPLY_ENERGY_FULL_DESIGN=24000000\nPOWER_SUPPLY_POWER_NOW=0\n\
        POWER_SUPPLY_CYCLE_COUNT=0\n";

    impl Tree {
        fn with_battery(self, name: &str, uevent: &str) -> Tree {
            let battery = format!("{POWER_SUPPLY}/{name}");
            self.with(&format!("{battery}/type"), "Battery\n")
                .with(&format!("{battery}/capacity"), "60\n")
                .with(&format!("{battery}/uevent"), uevent)
        }

        fn sys(&self) -> Sys {
            Sys::new(self.0.clone(), self.0.clone(), self.0.clone())
        }

        fn battery_info(&self) -> Info {
            let at = ReadTime {
                mono: 1000.0,
                wall: 1_800_000_000.0,
            };
            info::battery_info(&self.sys(), &mut Eta::default(), at).expect("a battery in the tree")
        }
    }

    #[test]
    fn a_watt_hour_battery_shows_its_draw_its_time_left_and_its_size() {
        let info = Tree::new("watt-hours")
            .with_battery("BAT0", WATT_HOUR_BATTERY)
            .battery_info();
        assert_eq!(
            (info.capacity, info.health, info.cycles),
            (60, Some(88), 212)
        );
        assert!((info.watts - 10.0).abs() < 1e-9);
        assert_eq!(info.seconds, Some(3 * 3600));
        assert_eq!(
            view::capacity_text(&info, None).as_deref(),
            Some("50.00 of 57.00 Wh")
        );
    }

    #[test]
    fn a_battery_by_another_name_is_still_the_battery() {
        let info = Tree::new("other-name")
            .with_battery("CMB0", WATT_HOUR_BATTERY)
            .battery_info();
        assert_eq!(info.capacity, 60);
    }

    #[test]
    fn two_batteries_show_as_one_with_each_ones_wear() {
        let info = Tree::new("two-batteries")
            .with_battery("BAT0", WATT_HOUR_BATTERY)
            .with_battery("BAT1", SECOND_WATT_HOUR_BATTERY)
            .battery_info();
        assert_eq!((info.capacity, info.status.as_str()), (71, "Discharging"));
        assert_eq!((info.now, info.full), (50_000_000, 70_000_000));
        assert_eq!(info.seconds, Some(5 * 3600));
        let shown = view::battery(Some(&info), false, "Balanced", 20);
        assert_eq!(shown["footer"], "Health 88% and 83% · 212 cycles");
    }

    #[test]
    fn a_charge_limit_counts_only_when_every_battery_holds_it() {
        let limit = |name: &str| format!("{POWER_SUPPLY}/{name}/{CHARGE_LIMIT}");
        let tree = Tree::new("limits")
            .with_battery("BAT0", WATT_HOUR_BATTERY)
            .with_battery("BAT1", SECOND_WATT_HOUR_BATTERY)
            .with(&limit("BAT0"), "80\n")
            .with(&limit("BAT1"), "80\n");
        assert_eq!(tree.sys().limit_in_effect(), Some(80));
        assert_eq!(tree.sys().limit_paths().len(), 2);
        let uneven = tree.with(&limit("BAT1"), "100\n");
        assert_eq!(uneven.sys().limit_in_effect(), None);
    }
}
