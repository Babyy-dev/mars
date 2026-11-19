use std::path::PathBuf;

use crate::mailbox::CmdError;
use crate::util::file_chooser::{self, Ask};
use crate::util::xdg;

const TITLE: &str = "Font";
const FILTER: &str = "Fonts";
const GLOBS: [&str; 4] = ["*.ttf", "*.otf", "*.TTF", "*.OTF"];
const DOWNLOADS: &str = "Downloads";

pub(super) async fn file_chosen() -> Result<Option<PathBuf>, CmdError> {
    let failed = |error: &dyn std::fmt::Display| CmdError::new("failed", error.to_string());
    let conn = zbus::Connection::session()
        .await
        .map_err(|error| failed(&error))?;
    let downloads = xdg::home().join(DOWNLOADS);
    let ask = Ask {
        title: TITLE,
        filter_name: FILTER,
        globs: &GLOBS,
        multiple: false,
        folder: downloads.is_dir().then_some(downloads.as_path()),
    };
    let chosen = file_chooser::files_chosen(&conn, &ask)
        .await
        .map_err(|error| failed(&error))?;
    Ok(chosen.into_iter().next())
}
