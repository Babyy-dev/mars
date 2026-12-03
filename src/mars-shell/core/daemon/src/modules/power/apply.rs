use std::fs;
use std::io;
use std::path::Path;

use serde_json::Value;
use thiserror::Error;

use super::info;
use super::info::FirmwareSwitch;
use super::root_writer::{self, WriteFailure};
use super::sys::{self, ModeSource, PROFILE, Sys};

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

fn not_a_mode(profile: &str) -> WriteFailure {
    WriteFailure::Refused(format!("{profile} is not a mode of this machine"))
}

fn no_limit_file() -> ApplyError {
    ApplyError::Failed("no charge_control_end_threshold on this battery".into())
}

impl Sys {
    pub(super) fn write(&self, file: &Path, value: &str) -> Result<(), WriteFailure> {
        let socket = self.path(root_writer::SOCKET);
        if socket.exists() {
            return root_writer::write(&socket, file, value);
        }
        Ok(fs::write(file, value)?)
    }

    pub(super) fn write_mode(&self, profile: &str) -> Result<(), WriteFailure> {
        match &self.modes {
            ModeSource::Firmware => self.write(&self.path(PROFILE), profile),
            ModeSource::CpuPreference(cpu) => {
                let offered = cpu.choices.iter().any(|choice| choice == profile);
                let Some(mode) = info::mode(profile).filter(|_| offered) else {
                    return Err(not_a_mode(profile));
                };
                self.rest_cpus_at(mode.energy_preference)?;
                Ok(sys::replace_file(&self.kept_mode_file(), profile)?)
            }
            ModeSource::Absent => Err(not_a_mode(profile)),
        }
    }

    fn rest_cpus_at(&self, preference: &str) -> io::Result<()> {
        let mut rested = Ok(());
        for file in sys::energy_preference_files(&self.root) {
            if fs::read_to_string(&file).is_ok_and(|c| c.trim() == preference) {
                continue;
            }
            if let Err(error) = fs::write(&file, preference) {
                log::debug!("power: {}: {error}", file.display());
                rested = Err(error);
            }
        }
        rested
    }

    pub(super) fn set_profile(&self, profile: &str) -> Result<(), ApplyError> {
        self.write_mode(profile)?;
        if let (ModeSource::Firmware, Some(mode)) = (&self.modes, info::mode(profile)) {
            self.set_energy_preference_where_allowed(mode.energy_preference);
        }
        if !self.on_ac() {
            self.save_state(vec![("profile", profile.into())])?;
        }
        Ok(())
    }

    pub(super) fn set_energy_preference_where_allowed(&self, preference: &str) {
        self.rest_cpus_at(preference).ok();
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

    pub(super) fn set_firmware_switch(
        &self,
        switch: &FirmwareSwitch,
        on: bool,
    ) -> Result<(), ApplyError> {
        let (file, content) = self.switch_file(switch).ok_or_else(|| {
            ApplyError::Failed(format!("this machine has no {} switch", switch.id))
        })?;
        if switch.file.is_on(&content) == on {
            return Ok(());
        }
        Ok(self.write(&file, switch.file.value(on))?)
    }
}
