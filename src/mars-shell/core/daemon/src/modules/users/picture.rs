use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use mars_picture::{Channels, Picture, PictureError, Size};

use crate::util::xdg;

pub(super) const ACCOUNTS_DAEMON_LIMIT: u64 = 1_048_576;
const LONGEST_SIDE: usize = 480;
const SCALED_NAME: &str = "mars-account-picture";
const WITH_ALPHA: &str = "png";
const WITHOUT_ALPHA: &str = "jpg";

static SCALED: AtomicU64 = AtomicU64::new(0);

pub(super) fn scaled_down(chosen: &Path) -> Result<PathBuf, PictureError> {
    let picture = Picture::decoded(&fs::read(chosen)?)?;
    let small = picture.resized(fitting(picture.width, picture.height));
    let extension = if small.channels == Channels::Rgba {
        WITH_ALPHA
    } else {
        WITHOUT_ALPHA
    };
    let number = SCALED.fetch_add(1, Ordering::Relaxed);
    let path = xdg::runtime().join(format!("{SCALED_NAME}-{number}.{extension}"));
    small.save(&path)?;
    Ok(path)
}

fn fitting(width: usize, height: usize) -> Size {
    let longest = width.max(height).max(1);
    if longest <= LONGEST_SIDE {
        return Size { width, height };
    }
    let scaled = |side: usize| (side * LONGEST_SIDE / longest).max(1);
    Size {
        width: scaled(width),
        height: scaled(height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_fits_the_longest_side_keeping_its_shape() {
        let size = fitting(4000, 3000);
        assert_eq!((size.width, size.height), (480, 360));
        let size = fitting(300, 200);
        assert_eq!((size.width, size.height), (300, 200));
    }
}
