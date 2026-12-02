use std::fmt;
use std::str::FromStr;

use thiserror::Error;

use super::building::Rgb;
use crate::util::colour::Rgba;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct HexColour(String);

#[derive(Debug, Error)]
#[error("{0:?} isn't a colour like #RRGGBB")]
pub(super) struct NotAColour(String);

impl FromStr for HexColour {
    type Err = NotAColour;

    fn from_str(text: &str) -> Result<HexColour, NotAColour> {
        match Rgba::from_rrggbb(text) {
            Some(_) => Ok(HexColour(text.to_ascii_uppercase())),
            None => Err(NotAColour(text.to_string())),
        }
    }
}

impl fmt::Display for HexColour {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl HexColour {
    #[must_use]
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub(super) fn rgb(&self) -> Rgb {
        let channels = Rgba::from_rrggbb(&self.0).expect("a HexColour was parsed as #RRGGBB");
        Rgb {
            red: channels.red,
            green: channels.green,
            blue: channels.blue,
        }
    }
}
