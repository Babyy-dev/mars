use std::collections::HashSet;
use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process;

use serde_json::{Value, json};

use super::choice::PackageChange;
use super::facts::Facts;
use super::firmware_gaps::addresses_missing_firmware;
use super::out_of_tree::any_alias_matches;
use super::page;
use super::places::Places;
use super::trial_file::{OffReason, Trial, TrialState};

const BOOTED_AT: i64 = 1_765_000_000;
const DISPLAY: &str = "0x030000";
const DISPLAY_3D: &str = "0x030200";
const WIRELESS: &str = "0x028000";
const AUDIO: &str = "0x040300";
const LAPTOP_NVIDIA: &str = "0000:01:00.0";
const LAPTOP_INTEL: &str = "0000:00:02.0";

struct Machine {
    root: PathBuf,
}

impl Machine {
    fn new(name: &str) -> Machine {
        let root = env::temp_dir().join(format!("mars-drivers-{}-{name}", process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        let machine = Machine { root };
        machine.file("proc/stat", &format!("cpu 1 2 3\nbtime {BOOTED_AT}\n"));
        machine.file(
            "proc/cpuinfo",
            "vendor_id\t: GenuineIntel\nmodel name\t: Intel(R) Core(TM) Ultra 7 258V\n",
        );
        machine.file(
            "sys/kernel/security/lockdown",
            "[none] integrity confidentiality\n",
        );
        machine.file("var/lib/pacman/local/ALPM_DB_VERSION", "9\n");
        machine
    }

    fn file(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn pci(&self, address: &str, class: &str, id: (&str, &str), driver: Option<&str>) {
        let folder = format!("sys/bus/pci/devices/{address}");
        self.file(&format!("{folder}/class"), &format!("{class}\n"));
        self.file(&format!("{folder}/vendor"), &format!("0x{}\n", id.0));
        self.file(&format!("{folder}/device"), &format!("0x{}\n", id.1));
        let modalias = format!(
            "pci:v0000{}d0000{}sv00001234sd00005678bc{}sc{}i00\n",
            id.0.to_uppercase(),
            id.1.to_uppercase(),
            &class[2..4],
            &class[4..6],
        );
        self.file(&format!("{folder}/modalias"), &modalias);
        if let Some(driver) = driver {
            let target = self.root.join("sys/bus/pci/drivers").join(driver);
            fs::create_dir_all(&target).unwrap();
            symlink(&target, self.root.join(&folder).join("driver")).unwrap();
        }
    }

    fn kernel(&self, release: &str, package: &str) {
        self.unowned_kernel(release, package);
        self.file(
            &format!("var/lib/pacman/local/{package}-1.0-1/files"),
            &format!("%FILES%\nusr/\nusr/lib/modules/{release}/vmlinuz\n\n"),
        );
    }

    fn unowned_kernel(&self, release: &str, package: &str) {
        self.file(
            &format!("usr/lib/modules/{release}/pkgbase"),
            &format!("{package}\n"),
        );
        self.file(&format!("usr/lib/modules/{release}/vmlinuz"), "");
    }

    fn running(&self, release: &str, modules_alias: &str) {
        self.file("proc/sys/kernel/osrelease", &format!("{release}\n"));
        self.file(
            &format!("usr/lib/modules/{release}/modules.alias"),
            modules_alias,
        );
    }

    fn package(&self, name: &str, installed_at: i64) {
        self.file(
            &format!("var/lib/pacman/local/{name}-1.0-1/desc"),
            &format!("%NAME%\n{name}\n\n%VERSION%\n1.0-1\n\n%INSTALLDATE%\n{installed_at}\n\n"),
        );
    }

    fn loaded(&self, module: &str) {
        self.file(&format!("sys/module/{module}/version"), "620.73.04\n");
    }

    fn facts(&self) -> Facts {
        Facts::read(&Places::under(self.root.clone()), true, HashSet::new())
    }

    fn page(&self) -> Value {
        page::page(&self.facts())
    }

    fn install(&self, device: &str, choice: &str) -> Vec<String> {
        match page::chosen(&self.facts(), device, choice).unwrap().change {
            Some(PackageChange::Install(names)) => names,
            other => panic!("{choice} on {device} installs nothing: {other:?}"),
        }
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

fn hybrid_laptop(name: &str, kernels: &[(&str, &str)]) -> Machine {
    let machine = Machine::new(name);
    machine.pci(LAPTOP_INTEL, DISPLAY, ("8086", "64a0"), Some("xe"));
    machine.pci(LAPTOP_NVIDIA, DISPLAY_3D, ("10de", "25a2"), Some("nouveau"));
    machine.pci(
        "0000:00:1f.3",
        AUDIO,
        ("8086", "a828"),
        Some("sof-audio-pci-intel-lnl"),
    );
    for (release, package) in kernels {
        machine.kernel(release, package);
    }
    machine.running(kernels[0].0, "");
    machine.package("intel-ucode", BOOTED_AT - 100);
    machine
}

fn device<'page>(page: &'page Value, id: &str) -> &'page Value {
    page["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["devices"].as_array().unwrap())
        .find(|device| device["id"] == json!(id))
        .unwrap_or_else(|| panic!("no device {id} in {page}"))
}

fn choice<'page>(page: &'page Value, id: &str, choice: &str) -> &'page Value {
    device(page, id)["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["id"] == json!(choice))
        .unwrap_or_else(|| panic!("no choice {choice} on {id}"))
}

fn nvidia_id() -> String {
    format!("pci:{LAPTOP_NVIDIA}")
}

#[test]
fn a_turing_card_on_a_zen_kernel_offers_the_dkms_driver_recommended_with_a_battery_warning() {
    let machine = hybrid_laptop("zen", &[("7.3.6-zen1-1-zen", "linux-zen")]);
    let page = machine.page();
    let built_in = choice(&page, &nvidia_id(), "builtin");
    assert_eq!(built_in["in_use"], json!(true));
    assert_eq!(built_in["action"], Value::Null);
    let nvidia = choice(&page, &nvidia_id(), "nvidia");
    assert_eq!(nvidia["action"], json!("install"));
    assert_eq!(nvidia["recommended"], json!(true));
    assert!(nvidia["warn"].as_str().unwrap().contains("battery"));
    assert_eq!(
        page["summary"],
        json!("One driver is recommended for this computer.")
    );
    assert_eq!(
        machine.install(&nvidia_id(), "nvidia"),
        [
            "nvidia-open-dkms",
            "linux-zen-headers",
            "libva-nvidia-driver"
        ]
    );
}

#[test]
fn prebuilt_modules_are_used_only_when_every_kernel_has_one() {
    let stock = hybrid_laptop(
        "stock",
        &[("7.3.6-arch1-1", "linux"), ("6.12.9-1-lts", "linux-lts")],
    );
    assert_eq!(
        stock.install(&nvidia_id(), "nvidia"),
        ["nvidia-open", "nvidia-open-lts", "libva-nvidia-driver"]
    );
    let mixed = hybrid_laptop(
        "mixed",
        &[
            ("7.3.6-arch1-1", "linux"),
            ("7.3.6-zen1-1-zen", "linux-zen"),
        ],
    );
    assert_eq!(
        mixed.install(&nvidia_id(), "nvidia"),
        [
            "nvidia-open-dkms",
            "linux-headers",
            "linux-zen-headers",
            "libva-nvidia-driver"
        ]
    );
}

#[test]
fn a_kernel_is_a_modules_folder_with_an_image_its_package_owns() {
    let machine = hybrid_laptop("owned", &[("7.3.6-arch1-1", "linux")]);
    machine.unowned_kernel("7.3.5-arch1-1", "linux");
    machine.unowned_kernel("7.3.6-zen1-1-zen", "linux-zen");
    machine.file("usr/lib/modules/6.12.9-1-lts/pkgbase", "linux-lts\n");
    assert_eq!(
        machine.install(&nvidia_id(), "nvidia"),
        ["nvidia-open", "libva-nvidia-driver"]
    );
}

#[test]
fn games_get_the_32_bit_driver_when_the_32_bit_loader_is_installed() {
    let machine = hybrid_laptop("lib32", &[("7.3.6-arch1-1", "linux")]);
    machine.package("lib32-vulkan-icd-loader", BOOTED_AT - 100);
    assert_eq!(
        machine.install(&nvidia_id(), "nvidia"),
        ["nvidia-open", "libva-nvidia-driver", "lib32-nvidia-utils"]
    );
}

#[test]
fn a_locked_down_system_can_not_take_unsigned_drivers() {
    let machine = hybrid_laptop("locked", &[("7.3.6-arch1-1", "linux")]);
    machine.file(
        "sys/kernel/security/lockdown",
        "none [integrity] confidentiality\n",
    );
    let page = machine.page();
    let nvidia = choice(&page, &nvidia_id(), "nvidia");
    assert_eq!(
        nvidia["unavailable"],
        json!("This system only loads signed drivers")
    );
    assert_eq!(
        page["summary"],
        json!("Everything here works with the drivers built into Mars.")
    );
    let refused = page::chosen(&machine.facts(), &nvidia_id(), "nvidia").unwrap();
    assert!(refused.unavailable.is_some());
}

#[test]
fn a_card_older_than_turing_says_why_and_offers_nothing() {
    let machine = Machine::new("pascal");
    machine.pci(LAPTOP_NVIDIA, DISPLAY, ("10de", "1c8d"), Some("nouveau"));
    machine.kernel("7.3.6-arch1-1", "linux");
    machine.running("7.3.6-arch1-1", "");
    let page = machine.page();
    let card = device(&page, &nvidia_id());
    assert_eq!(card["choices"], json!([]));
    assert!(card["note"].as_str().unwrap().contains("no longer"));
    assert_eq!(card["driver"], json!("Built-in driver (nouveau, NVK)"));
}

#[test]
fn a_driver_installed_since_boot_and_not_loaded_waits_for_a_restart() {
    let machine = hybrid_laptop("restart", &[("7.3.6-arch1-1", "linux")]);
    machine.package("nvidia-open", BOOTED_AT + 60);
    machine.package("libva-nvidia-driver", BOOTED_AT + 60);
    let page = machine.page();
    assert_eq!(page["restart"], json!("to_use"));
    assert_eq!(
        page["summary"],
        json!("Restart to finish changing drivers.")
    );
    let nvidia = choice(&page, &nvidia_id(), "nvidia");
    assert_eq!(nvidia["action"], json!("remove"));
    assert_eq!(
        choice(&page, &nvidia_id(), "builtin")["action"],
        json!("use")
    );
    let going_back = page::chosen(&machine.facts(), &nvidia_id(), "builtin").unwrap();
    assert_eq!(
        going_back.change,
        Some(PackageChange::Remove(vec![
            "nvidia-open".to_string(),
            "libva-nvidia-driver".to_string(),
        ]))
    );
}

#[test]
fn a_driver_still_loaded_after_its_removal_waits_for_a_restart_to_finish() {
    let machine = hybrid_laptop("finish", &[("7.3.6-arch1-1", "linux")]);
    machine.loaded("nvidia");
    assert_eq!(machine.page()["restart"], json!("to_finish"));
}

#[test]
fn the_trial_says_whether_the_tried_driver_drives_the_card() {
    let machine = Machine::new("trial");
    machine.pci(LAPTOP_NVIDIA, DISPLAY, ("10de", "2684"), Some("nvidia"));
    machine.kernel("7.3.6-arch1-1", "linux");
    machine.running("7.3.6-arch1-1", "");
    machine.package("nvidia-open", BOOTED_AT - 60);
    machine.loaded("nvidia");
    machine.file(
        "var/lib/mars-drivers/trial",
        &format!(
            "device={LAPTOP_NVIDIA}\nto=nvidia\nfrom=nouveau\npackages=nvidia-open\n\
             started=1765000000\nboots=1\n"
        ),
    );
    let page = machine.page();
    assert_eq!(page["trial"]["bound"], json!(true));
    assert_eq!(page["trial"]["device"], json!(nvidia_id()));
    assert_eq!(page["off"], Value::Null);
    assert_eq!(
        device(&page, &nvidia_id())["driver"],
        json!("NVIDIA driver 620.73.04")
    );
    assert_eq!(choice(&page, &nvidia_id(), "nvidia")["in_use"], json!(true));
}

#[test]
fn trial_files_are_key_value_lines_and_incomplete_ones_are_no_trial() {
    let trial = Trial::parse("device=0000:01:00.0\nto=nvidia\nfrom=\nboots=0\nstarted=5\nnew=x\n");
    assert_eq!(trial.unwrap().from, "");
    assert_eq!(
        Trial::parse("device=0000:01:00.0\nto=nvidia\nboots=0\n"),
        None
    );
    let folder = env::temp_dir().join(format!("mars-drivers-{}-off", process::id()));
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("off"),
        "why=no_module\nkernel=7.3.6-zen1-1-zen\nat=9\n",
    )
    .unwrap();
    let state = TrialState::read(&folder);
    fs::remove_dir_all(&folder).unwrap();
    let off = state.off.unwrap();
    assert_eq!(off.why, OffReason::NoModule);
    assert_eq!(off.kernel.as_deref(), Some("7.3.6-zen1-1-zen"));
    assert_eq!(state.trial, None);
}

#[test]
fn a_broadcom_chip_no_kernel_driver_takes_is_offered_broadcoms_driver() {
    let machine = Machine::new("wl");
    machine.pci("0000:02:00.0", WIRELESS, ("14e4", "4331"), None);
    machine.kernel("7.3.6-zen1-1-zen", "linux-zen");
    machine.running(
        "7.3.6-zen1-1-zen",
        "alias pci:v00008086d*sv*sd*bc02sc80i* iwlwifi\n",
    );
    let page = machine.page();
    let wl = choice(&page, "pci:0000:02:00.0", "wl");
    assert_eq!(wl["action"], json!("install"));
    assert_eq!(
        device(&page, "pci:0000:02:00.0")["driver"],
        json!("No driver")
    );
    assert_eq!(
        machine.install("pci:0000:02:00.0", "wl"),
        ["broadcom-wl-dkms", "linux-zen-headers"]
    );
}

#[test]
fn a_broadcom_chip_the_kernel_has_a_driver_for_is_left_alone() {
    let machine = Machine::new("brcmfmac");
    machine.pci("0000:02:00.0", WIRELESS, ("14e4", "4433"), None);
    machine.kernel("7.3.6-arch1-1", "linux");
    machine.running(
        "7.3.6-arch1-1",
        "alias pci:v000014E4d00004433sv*sd*bc02sc80i* brcmfmac\n",
    );
    let page = machine.page();
    assert_eq!(device(&page, "pci:0000:02:00.0")["choices"], json!([]));
}

#[test]
fn a_bcm4360_behind_the_bus_bridge_still_needs_broadcoms_driver() {
    let machine = Machine::new("bcm4360");
    machine.pci(
        "0000:02:00.0",
        WIRELESS,
        ("14e4", "43a0"),
        Some("bcma-pci-bridge"),
    );
    machine.kernel("7.3.6-arch1-1", "linux");
    machine.running("7.3.6-arch1-1", "");
    assert_eq!(machine.install("pci:0000:02:00.0", "wl"), ["broadcom-wl"]);
}

#[test]
fn an_intel_machine_has_nothing_to_offer_and_says_so() {
    let machine = Machine::new("intel");
    machine.pci(LAPTOP_INTEL, DISPLAY, ("8086", "64a0"), Some("xe"));
    machine.pci("0000:00:14.3", WIRELESS, ("8086", "a840"), Some("iwlwifi"));
    machine.kernel("7.3.6-arch1-1", "linux");
    machine.running("7.3.6-arch1-1", "");
    machine.package("intel-ucode", BOOTED_AT - 100);
    let page = machine.page();
    assert_eq!(
        page["summary"],
        json!("Everything here works with the drivers built into Mars.")
    );
    assert_eq!(page["restart"], json!("none"));
    let kinds: Vec<&Value> = page["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| &group["kind"])
        .collect();
    assert_eq!(
        kinds,
        [&json!("graphics"), &json!("network"), &json!("processor")]
    );
    assert_eq!(
        device(&page, "pci:0000:00:14.3")["driver"],
        json!("Built-in driver (iwlwifi)")
    );
    assert_eq!(choice(&page, "cpu", "microcode")["in_use"], json!(true));
}

#[test]
fn missing_microcode_is_offered_for_the_processors_maker() {
    let machine = Machine::new("ucode");
    machine.kernel("7.3.6-arch1-1", "linux");
    machine.running("7.3.6-arch1-1", "");
    assert_eq!(machine.install("cpu", "microcode"), ["intel-ucode"]);
}

#[test]
fn a_device_that_failed_to_load_its_firmware_this_boot_is_named_by_address() {
    let lines = "iwlwifi 0000:00:14.3: Direct firmware load for iwlwifi-bz-b0-fm-c0-101.ucode \
                 failed with error -2\n\
                 snd_hda_intel 0000:00:1f.3: enabling device\n";
    assert_eq!(
        addresses_missing_firmware(lines),
        HashSet::from(["0000:00:14.3".to_string()])
    );
}

#[test]
fn module_aliases_match_with_stars_and_question_marks() {
    let aliases = "# Aliases extracted from modules themselves.\n\
                   alias pci:v000014E4d00004433sv*sd*bc02sc80i* brcmfmac\n\
                   alias pci:v00008086d0000A84?sv*sd*bc*sc*i* iwlwifi\n";
    assert!(any_alias_matches(
        aliases,
        "pci:v00008086d0000A840sv00008086sd00000094bc02sc80i00"
    ));
    assert!(any_alias_matches(
        aliases,
        "pci:v000014E4d00004433sv0sd0bc02sc80i00"
    ));
    assert!(!any_alias_matches(
        aliases,
        "pci:v000014E4d000043A0sv0sd0bc02sc80i00"
    ));
    assert!(!any_alias_matches(aliases, ""));
}
