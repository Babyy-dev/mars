use std::fs;
use std::path::Path;

use crate::util::sysfs;

const DEVICES: &str = "/sys/bus/pci/devices";
const DRIVER_LINK: &str = "driver";
const HEX_PREFIX: &str = "0x";
const ID_PREFIX: &str = "pci:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Graphics,
    Network,
    Sound,
}

#[derive(Clone, Debug)]
pub(super) struct PciFunction {
    pub(super) address: String,
    pub(super) group: Group,
    pub(super) vendor: String,
    pub(super) device: String,
    pub(super) modalias: String,
    pub(super) driver: Option<String>,
}

impl Group {
    #[must_use]
    fn of_class(class: u32) -> Option<Group> {
        match class >> 8 {
            0x0300 | 0x0302 => Some(Group::Graphics),
            0x0280 => Some(Group::Network),
            0x0401 | 0x0403 => Some(Group::Sound),
            _ => None,
        }
    }
}

impl PciFunction {
    #[must_use]
    pub(super) fn device_id(&self) -> u32 {
        u32::from_str_radix(&self.device, 16).unwrap_or_default()
    }
}

#[must_use]
pub(super) fn id_of(address: &str) -> String {
    format!("{ID_PREFIX}{address}")
}

#[must_use]
pub(super) fn grouped_functions(root: &Path) -> Vec<PciFunction> {
    let devices = root.join(DEVICES.trim_start_matches('/'));
    let Ok(entries) = fs::read_dir(&devices) else {
        return Vec::new();
    };
    let mut functions: Vec<PciFunction> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| function_at(&entry.path()))
        .collect();
    functions.sort_by(|one, other| one.address.cmp(&other.address));
    functions
}

#[must_use]
pub(super) fn driver_of(root: &Path, address: &str) -> Option<String> {
    bound_driver(&root.join(DEVICES.trim_start_matches('/')).join(address))
}

fn bound_driver(folder: &Path) -> Option<String> {
    let target = fs::read_link(folder.join(DRIVER_LINK)).ok()?;
    Some(target.file_name()?.to_str()?.to_string())
}

fn function_at(folder: &Path) -> Option<PciFunction> {
    let class = u32::from_str_radix(hex_field(folder, "class")?.as_str(), 16).ok()?;
    let group = Group::of_class(class)?;
    Some(PciFunction {
        address: folder.file_name()?.to_str()?.to_string(),
        group,
        vendor: hex_field(folder, "vendor")?,
        device: hex_field(folder, "device")?,
        modalias: sysfs::text(&folder.join("modalias")).unwrap_or_default(),
        driver: bound_driver(folder),
    })
}

fn hex_field(folder: &Path, name: &str) -> Option<String> {
    let text = sysfs::text(&folder.join(name))?;
    Some(text.trim_start_matches(HEX_PREFIX).to_ascii_lowercase())
}
