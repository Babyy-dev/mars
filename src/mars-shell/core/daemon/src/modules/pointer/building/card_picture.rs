use std::path::Path;

use super::build_error::BuildError;
use super::xcursor::read_xcursor;

pub(in crate::modules::pointer) fn largest_png(xcursor: &Path) -> Result<Vec<u8>, BuildError> {
    let images = read_xcursor(xcursor)?;
    let largest = images
        .iter()
        .max_by_key(|image| image.nominal)
        .ok_or_else(|| BuildError::NotXcursor {
            path: xcursor.to_path_buf(),
        })?;
    largest
        .pixels
        .encode_png()
        .map_err(|source| BuildError::Png {
            shape: xcursor.display().to_string(),
            source,
        })
}
