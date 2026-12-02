use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const BLOB_SHA_DIGITS: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct BlobSha(String);

#[derive(Debug, Error)]
#[error("{0:?} isn't a git blob sha (40 lower-case hex digits)")]
pub struct NotABlobSha(String);

impl FromStr for BlobSha {
    type Err = NotABlobSha;

    fn from_str(digits: &str) -> Result<BlobSha, NotABlobSha> {
        let is_blob_sha = digits.len() == BLOB_SHA_DIGITS
            && digits
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, 'a'..='f'));
        if is_blob_sha {
            Ok(BlobSha(digits.to_owned()))
        } else {
            Err(NotABlobSha(digits.to_owned()))
        }
    }
}

impl TryFrom<String> for BlobSha {
    type Error = NotABlobSha;

    fn try_from(digits: String) -> Result<BlobSha, NotABlobSha> {
        digits.parse()
    }
}

impl fmt::Display for BlobSha {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl BlobSha {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_forty_lower_case_hex_digits_are_a_blob_sha() {
        let blob_sha: BlobSha = "5df764a0ed49593422012eb70da1d7cf5d4fa198".parse().unwrap();
        assert_eq!(
            blob_sha.as_str(),
            "5df764a0ed49593422012eb70da1d7cf5d4fa198"
        );
        for not_a_blob_sha in [
            "",
            "5df7",
            "../../../../x",
            "5DF764A0ED49593422012EB70DA1D7CF5D4FA198",
        ] {
            assert!(
                not_a_blob_sha.parse::<BlobSha>().is_err(),
                "{not_a_blob_sha}"
            );
        }
    }

    #[test]
    fn a_blob_sha_is_read_back_only_when_valid() {
        let blob_sha: BlobSha = "5df764a0ed49593422012eb70da1d7cf5d4fa198".parse().unwrap();
        let written = serde_json::to_string(&blob_sha).unwrap();
        assert_eq!(written, "\"5df764a0ed49593422012eb70da1d7cf5d4fa198\"");
        assert_eq!(serde_json::from_str::<BlobSha>(&written).unwrap(), blob_sha);
        assert!(serde_json::from_str::<BlobSha>("\"../x\"").is_err());
    }
}
