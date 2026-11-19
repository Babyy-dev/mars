use std::fmt;
use std::str::FromStr;

use thiserror::Error;

use crate::modules::theme::settings_file::{
    CODE_FONT_TABLE, FontChoice, FontsSetting, TEXT_FONT_TABLE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum FontKind {
    Text,
    Code,
}

#[derive(Debug, Error)]
#[error("kind: \"text\" or \"code\"")]
pub(super) struct UnknownKind;

impl FontKind {
    pub(super) const ALL: [FontKind; 2] = [FontKind::Text, FontKind::Code];

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            FontKind::Text => "text",
            FontKind::Code => "code",
        }
    }

    #[must_use]
    pub(super) fn settings_table(self) -> &'static str {
        match self {
            FontKind::Text => TEXT_FONT_TABLE,
            FontKind::Code => CODE_FONT_TABLE,
        }
    }

    #[must_use]
    pub(super) fn chosen(self, setting: &FontsSetting) -> Option<&FontChoice> {
        match self {
            FontKind::Text => setting.text.as_ref(),
            FontKind::Code => setting.code.as_ref(),
        }
    }

    pub(super) fn set_chosen(self, setting: &mut FontsSetting, choice: Option<FontChoice>) {
        match self {
            FontKind::Text => setting.text = choice,
            FontKind::Code => setting.code = choice,
        }
    }
}

impl FromStr for FontKind {
    type Err = UnknownKind;

    fn from_str(word: &str) -> Result<FontKind, UnknownKind> {
        FontKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == word)
            .ok_or(UnknownKind)
    }
}

impl fmt::Display for FontKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}
