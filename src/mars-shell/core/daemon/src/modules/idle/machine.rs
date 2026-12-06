use std::process::Command;
use std::process::Stdio;

const VIRTUALIZATION_CHECK: &str = "systemd-detect-virt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Machine {
    Physical,
    Virtual,
}

impl Machine {
    #[must_use]
    pub(super) fn detected() -> Machine {
        let hypervisor_found = Command::new(VIRTUALIZATION_CHECK)
            .args(["--vm", "--quiet"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if hypervisor_found {
            Machine::Virtual
        } else {
            Machine::Physical
        }
    }
}
