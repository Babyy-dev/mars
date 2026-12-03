use std::fs;
use std::io;
use std::path::Path;

use serde_json::Value;
use thiserror::Error;

use super::info;
use super::root_writer::{self, WriteFailure};
use super::sys::{FIRMWARE, PROFILE, Sys};

const CPUS: &str = "sys/devices/system/cpu";
const ENERGY_PREFERENCE: &str = "cpufreq/energy_performance_preference";
const FULL: i64 = 100;
pub(super) const NO_ACCESS: &str = "No write access: run setup.sh to set up power control.";

#[derive(Debug, Error)]
pub(super) enum ApplyError {
    #[error("{NO_ACCESS}")]
    NoAccess,
    #[error("Couldn't apply: {0}")]
    Failed(String),
}

impl From<io::Error> for ApplyError {
    fn from(error: io::Error) -> ApplyError {
        if error.kind() == io::ErrorKind::PermissionDenied {
            return ApplyError::NoAccess;
        }
        let message = error.to_string();
        let reason = message.split(" (os error").next().unwrap_or(&message);
        ApplyError::Failed(reason.to_string())
    }
}

impl From<WriteFailure> for ApplyError {
    fn from(failure: WriteFailure) -> ApplyError {
        match failure {
            WriteFailure::Io(error) => ApplyError::from(error),
            WriteFailure::Refused(_) | WriteFailure::Unanswered => {
                ApplyError::Failed(failure.to_string())
            }
        }
    }
}

fn no_limit_file() -> ApplyError {
    ApplyError::Failed("no charge_control_end_threshold on this battery".into())
}

fn is_cpu_directory(name: &str) -> bool {
    name.strip_prefix("cpu")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

impl Sys {
    pub(super) fn write(&self, file: &Path, value: &str) -> Result<(), WriteFailure> {
        let socket = self.path(root_writer::SOCKET);
        if socket.exists() {
            return root_writer::write(&socket, file, value);
        }
        Ok(fs::write(file, value)?)
    }

    pub(super) fn set_profile(&self, profile: &str) -> Result<(), ApplyError> {
        self.write(&self.path(PROFILE), profile)?;
        if let Some(mode) = info::mode(profile) {
            self.set_energy_preference_where_allowed(mode.energy_preference);
        }
        if !self.on_ac() {
            self.save_state(vec![("profile", profile.into())])?;
        }
        Ok(())
    }

    pub(super) fn set_energy_preference_where_allowed(&self, preference: &str) {
        let Ok(listing) = fs::read_dir(self.path(CPUS)) else {
            return;
        };
        for entry in listing.flatten() {
            if !is_cpu_directory(&entry.file_name().to_string_lossy()) {
                continue;
            }
            let path = entry.path().join(ENERGY_PREFERENCE);
            let already = fs::read_to_string(&path).is_ok_and(|c| c.trim() == preference);
            if already || !path.exists() {
                continue;
            }
            if let Err(e) = fs::write(&path, preference) {
                log::debug!("power: {}: {e}", path.display());
            }
        }
    }

    pub(super) fn set_limit(&self, limit: i64) -> Result<(), ApplyError> {
        let path = self.limit_path().ok_or_else(no_limit_file)?;
        self.write(&path, &limit.to_string())?;
        self.save_state(vec![
            ("charge_limit", limit.into()),
            ("full_once", Value::Null),
        ])?;
        Ok(())
    }

    pub(super) fn set_full_once(&self, on: bool) -> Result<(), ApplyError> {
        let path = self.limit_path().ok_or_else(no_limit_file)?;
        let limit = self.saved_limit(&self.load_state());
        let charge_to = if on {
            FULL.to_string()
        } else {
            limit.to_string()
        };
        self.write(&path, &charge_to)?;
        self.save_state(vec![
            ("charge_limit", limit.into()),
            ("full_once", if on { true.into() } else { Value::Null }),
        ])?;
        Ok(())
    }

    pub(super) fn set_firmware_switch(&self, id: &str, on: bool) -> Result<(), ApplyError> {
        let path = self.path(FIRMWARE).join(id).join("current_value");
        Ok(self.write(&path, if on { "1" } else { "0" })?)
    }
}
