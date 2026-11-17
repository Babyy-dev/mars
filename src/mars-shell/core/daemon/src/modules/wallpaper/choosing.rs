use serde_json::json;

use crate::mailbox::{Cmd, CmdError};
use crate::util::file_chooser::{self, Ask};
use crate::util::xdg;

const TITLE: &str = "Wallpaper";
const FILTER: &str = "Pictures";
const GLOBS: [&str; 6] = ["*.jpg", "*.jpeg", "*.png", "*.JPG", "*.JPEG", "*.PNG"];
const PICTURES: &str = "Pictures";

pub(super) async fn answer(cmd: Cmd) {
    let failed = |error: &dyn std::fmt::Display| CmdError::new("failed", error.to_string());
    let conn = match zbus::Connection::session().await {
        Ok(conn) => conn,
        Err(error) => return cmd.reply.err(failed(&error)),
    };
    let pictures = xdg::home().join(PICTURES);
    let ask = Ask {
        title: TITLE,
        filter_name: FILTER,
        globs: &GLOBS,
        multiple: false,
        folder: pictures.is_dir().then_some(pictures.as_path()),
    };
    match file_chooser::files_chosen(&conn, &ask).await {
        Ok(chosen) => cmd.reply.ok(json!({"path": chosen.first()})),
        Err(error) => cmd.reply.err(failed(&error)),
    }
}
