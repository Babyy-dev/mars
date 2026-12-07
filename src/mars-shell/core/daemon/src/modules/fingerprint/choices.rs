use super::refusals;
use crate::mailbox::CmdError;
use crate::modules::theme::settings_file::{
    Entry, FINGERPRINT, FINGERPRINT_NAMES, FINGERPRINT_UNLOCK, FingerprintSetting,
};
use crate::modules::theme::trial::{Mode, SettingsFiles};

#[must_use]
pub(super) fn read(files: &SettingsFiles) -> FingerprintSetting {
    files.in_effect_or_default().fingerprint
}

pub(super) fn write_names(
    files: &SettingsFiles,
    names: Vec<(String, String)>,
) -> Result<(), CmdError> {
    let entry = if names.is_empty() {
        Entry::Absent
    } else {
        Entry::TextTable(names)
    };
    written(files, FINGERPRINT_NAMES, entry)
}

pub(super) fn write_unlock(files: &SettingsFiles, on: bool) -> Result<(), CmdError> {
    written(files, FINGERPRINT_UNLOCK, Entry::Flag(on))
}

fn written(files: &SettingsFiles, key: &str, entry: Entry) -> Result<(), CmdError> {
    files
        .written(Mode::Save, FINGERPRINT, &[(key, entry)])
        .map(drop)
        .map_err(|error| refusals::failed(&error))
}
