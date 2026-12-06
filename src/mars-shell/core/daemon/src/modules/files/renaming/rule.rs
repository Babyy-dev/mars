use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mailbox::CmdError;

const FIRST_NUMBER: i64 = 1;
const NUMBER_STEP: i64 = 1;
const NUMBER_DIGITS: u8 = 2;
const MOST_DIGITS: u8 = 9;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Rule {
    pub pieces: Vec<Piece>,
    #[serde(default)]
    pub case: Case,
    #[serde(default)]
    pub change: Change,
    #[serde(default)]
    pub inside: bool,
    #[serde(default)]
    pub per_folder: bool,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Piece {
    Text { text: String },
    Detail(Detail),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "piece", rename_all = "snake_case")]
pub(crate) enum Detail {
    Name(NameEdit),
    Number(Counter),
    Taken {
        #[serde(default)]
        format: DateFormat,
    },
    Modified {
        #[serde(default)]
        format: DateFormat,
    },
    Folder,
    Camera,
    PictureSize,
    Artist,
    Album,
    Title,
    Track,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct NameEdit {
    pub find: Option<String>,
    pub replace: Option<String>,
    pub match_case: bool,
    pub every: bool,
    pub regex: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Counter {
    pub start: i64,
    pub step: i64,
    pub digits: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DateFormat {
    #[default]
    Day,
    DayTime,
    Compact,
    Long,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Case {
    #[default]
    Keep,
    Lower,
    Upper,
    Title,
    Sentence,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Change {
    #[default]
    Name,
    Extension,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PieceKind {
    Name,
    Number,
    Taken,
    Modified,
    Folder,
    Camera,
    PictureSize,
    Artist,
    Album,
    Title,
    Track,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FactSource {
    Photo,
    Song,
}

impl Default for NameEdit {
    fn default() -> NameEdit {
        NameEdit {
            find: None,
            replace: None,
            match_case: false,
            every: true,
            regex: false,
        }
    }
}

impl Default for Counter {
    fn default() -> Counter {
        Counter {
            start: FIRST_NUMBER,
            step: NUMBER_STEP,
            digits: NUMBER_DIGITS,
        }
    }
}

impl Rule {
    pub(crate) fn from_args(args: &Value) -> Result<Rule, CmdError> {
        let asked = args.get("rule").cloned().unwrap_or_default();
        let rule: Rule = serde_json::from_value(asked)
            .map_err(|error| CmdError::bad_request(format!("rule: {error}")))?;
        let digits_fit = rule
            .counters()
            .all(|counter| (1..=MOST_DIGITS).contains(&counter.digits));
        if !digits_fit {
            return Err(CmdError::bad_request(format!(
                "rule: digits from 1 to {MOST_DIGITS}"
            )));
        }
        Ok(rule)
    }

    pub(crate) fn details(&self) -> impl Iterator<Item = &Detail> {
        self.pieces.iter().filter_map(|piece| match piece {
            Piece::Detail(detail) => Some(detail),
            Piece::Text { .. } => None,
        })
    }

    #[must_use]
    pub(crate) fn detail_of(&self, kind: PieceKind) -> Option<&Detail> {
        self.details().find(|detail| detail.kind() == kind)
    }

    fn counters(&self) -> impl Iterator<Item = &Counter> {
        self.details().filter_map(|detail| match detail {
            Detail::Number(counter) => Some(counter),
            _ => None,
        })
    }
}

impl Detail {
    #[must_use]
    pub(crate) fn kind(&self) -> PieceKind {
        match self {
            Detail::Name(_) => PieceKind::Name,
            Detail::Number(_) => PieceKind::Number,
            Detail::Taken { .. } => PieceKind::Taken,
            Detail::Modified { .. } => PieceKind::Modified,
            Detail::Folder => PieceKind::Folder,
            Detail::Camera => PieceKind::Camera,
            Detail::PictureSize => PieceKind::PictureSize,
            Detail::Artist => PieceKind::Artist,
            Detail::Album => PieceKind::Album,
            Detail::Title => PieceKind::Title,
            Detail::Track => PieceKind::Track,
        }
    }

    #[must_use]
    pub(crate) fn plain(kind: PieceKind) -> Detail {
        match kind {
            PieceKind::Name => Detail::Name(NameEdit::default()),
            PieceKind::Number => Detail::Number(Counter::default()),
            PieceKind::Taken => Detail::Taken {
                format: DateFormat::default(),
            },
            PieceKind::Modified => Detail::Modified {
                format: DateFormat::default(),
            },
            PieceKind::Folder => Detail::Folder,
            PieceKind::Camera => Detail::Camera,
            PieceKind::PictureSize => Detail::PictureSize,
            PieceKind::Artist => Detail::Artist,
            PieceKind::Album => Detail::Album,
            PieceKind::Title => Detail::Title,
            PieceKind::Track => Detail::Track,
        }
    }
}

impl Counter {
    #[must_use]
    pub(crate) fn text_at(&self, index: i64) -> String {
        let number = self.start.saturating_add(self.step.saturating_mul(index));
        let width = usize::from(self.digits);
        format!("{number:0width$}")
    }
}

impl PieceKind {
    pub(crate) const ALL: [PieceKind; 11] = [
        PieceKind::Name,
        PieceKind::Number,
        PieceKind::Taken,
        PieceKind::Modified,
        PieceKind::Folder,
        PieceKind::Camera,
        PieceKind::PictureSize,
        PieceKind::Artist,
        PieceKind::Album,
        PieceKind::Title,
        PieceKind::Track,
    ];

    #[must_use]
    pub(crate) fn key(self) -> &'static str {
        match self {
            PieceKind::Name => "name",
            PieceKind::Number => "number",
            PieceKind::Taken => "taken",
            PieceKind::Modified => "modified",
            PieceKind::Folder => "folder",
            PieceKind::Camera => "camera",
            PieceKind::PictureSize => "picture_size",
            PieceKind::Artist => "artist",
            PieceKind::Album => "album",
            PieceKind::Title => "title",
            PieceKind::Track => "track",
        }
    }

    #[must_use]
    pub(crate) fn source(self) -> Option<FactSource> {
        match self {
            PieceKind::Taken | PieceKind::Camera | PieceKind::PictureSize => {
                Some(FactSource::Photo)
            }
            PieceKind::Artist | PieceKind::Album | PieceKind::Title | PieceKind::Track => {
                Some(FactSource::Song)
            }
            PieceKind::Name | PieceKind::Number | PieceKind::Modified | PieceKind::Folder => None,
        }
    }
}
