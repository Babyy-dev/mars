use crate::blob_sha::BlobSha;

const MADE_AHEAD_REPO: &str =
    "https://raw.githubusercontent.com/marsian83/mars-wallpaper-thumbs/main/";
pub const THUMBS_FOLDER: &str = "thumbs";
pub const THUMB_WIDTH: usize = 480;
pub const THUMB_HEIGHT: usize = 300;
pub const THUMB_EXTENSION: &str = "jpg";
const SHARD_DIGITS: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MadeAhead {
    blob_sha: BlobSha,
}

impl MadeAhead {
    #[must_use]
    pub fn for_blob(blob_sha: BlobSha) -> MadeAhead {
        MadeAhead { blob_sha }
    }

    #[must_use]
    pub fn path(&self) -> String {
        let blob_sha = self.blob_sha.as_str();
        let shard = &blob_sha[..SHARD_DIGITS];
        format!("{THUMBS_FOLDER}/{shard}/{blob_sha}.{THUMB_EXTENSION}")
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("{MADE_AHEAD_REPO}{}", self.path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_made_ahead_thumb_is_found_by_the_pictures_blob_sha() {
        let thumb =
            MadeAhead::for_blob("5df764a0ed49593422012eb70da1d7cf5d4fa198".parse().unwrap());
        assert_eq!(
            thumb.path(),
            "thumbs/5d/5df764a0ed49593422012eb70da1d7cf5d4fa198.jpg"
        );
        assert_eq!(
            thumb.url(),
            "https://raw.githubusercontent.com/marsian83/mars-wallpaper-thumbs/main/thumbs/5d/5df764a0ed49593422012eb70da1d7cf5d4fa198.jpg"
        );
    }
}
