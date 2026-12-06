use std::collections::HashSet;
use std::process::{Command, Stdio};

const FAILED_LOAD: &str = "Direct firmware load for ";
const FAILED: &str = " failed with error ";

#[must_use]
pub(super) fn devices_missing_firmware() -> HashSet<String> {
    let output = Command::new("journalctl")
        .args(["--dmesg", "--boot", "--output=cat", "--no-pager", "--quiet"])
        .arg(format!("--grep={FAILED_LOAD}"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(output) => addresses_missing_firmware(&String::from_utf8_lossy(&output.stdout)),
        Err(error) => {
            log::info!("drivers: reading the kernel's firmware loads: {error}");
            HashSet::new()
        }
    }
}

#[must_use]
pub(super) fn addresses_missing_firmware(kernel_lines: &str) -> HashSet<String> {
    kernel_lines
        .lines()
        .filter(|line| line.contains(FAILED_LOAD) && line.contains(FAILED))
        .filter_map(|line| {
            let (prefix, _) = line.split_once(": ")?;
            let (_driver, address) = prefix.rsplit_once(' ')?;
            Some(address.to_string())
        })
        .collect()
}
