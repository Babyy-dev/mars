use crate::modules::theme::settings_file::{
    self, Edit, Entry, POINTER, SettingsError, Update, WhenMissing,
};
use crate::modules::theme::trial::SettingsFiles;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TrialWhenAsked {
    Open,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TrialWrite {
    Written,
    TrialEnded,
}

pub(super) async fn trial_when_asked(files: &SettingsFiles) -> TrialWhenAsked {
    if tokio::fs::metadata(&files.trial).await.is_ok() {
        TrialWhenAsked::Open
    } else {
        TrialWhenAsked::Closed
    }
}

pub(super) fn written_if_still_trying(
    files: &SettingsFiles,
    entries: &[(&str, Entry)],
    trial: TrialWhenAsked,
) -> Result<TrialWrite, SettingsError> {
    let edit = Edit {
        path: &files.trial,
        when_missing: match trial {
            TrialWhenAsked::Open => WhenMissing::Leave,
            TrialWhenAsked::Closed => WhenMissing::StartFrom(&files.saved),
        },
        table_name: POINTER,
        entries,
    };
    Ok(match settings_file::edited(&edit, |_| true)? {
        Update::Written(_) => TrialWrite::Written,
        Update::Unchanged(_) => TrialWrite::TrialEnded,
    })
}
