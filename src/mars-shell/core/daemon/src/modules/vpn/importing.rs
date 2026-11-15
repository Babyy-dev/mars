use std::path::PathBuf;

use serde_json::{Value, json};

use super::import::{self, Imported};
use super::keeper::ICON;
use super::model::Paths;
use super::tunnel::VpnError;
use crate::mailbox::{Cmd, CmdError};
use crate::module::Ctx;
use crate::util::file_chooser::{self, Ask};

const TITLE: &str = "Add VPN Servers";
const FILTER: &str = "WireGuard configs (.conf, .zip)";
const GLOBS: [&str; 2] = ["*.conf", "*.zip"];
const ICON_WARNING: &str = "dialog-warning-symbolic";

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChosenBy {
    TheChooser,
    TheCaller,
}

fn servers(count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("Added {count} server{plural}")
}

fn given_paths(args: &Value) -> Option<Vec<PathBuf>> {
    let given = args.get("paths")?.as_array()?;
    Some(
        given
            .iter()
            .filter_map(Value::as_str)
            .map(PathBuf::from)
            .collect(),
    )
}

async fn chosen_in_the_portal() -> Result<Vec<PathBuf>, CmdError> {
    let failed = |e: &dyn std::fmt::Display| CmdError::new("failed", e.to_string());
    let conn = zbus::Connection::session().await.map_err(|e| failed(&e))?;
    let folder = import::downloads_folder();
    let ask = Ask {
        title: TITLE,
        filter_name: FILTER,
        globs: &GLOBS,
        multiple: true,
        folder: folder.as_deref(),
    };
    file_chooser::files_chosen(&conn, &ask)
        .await
        .map_err(|e| failed(&e))
}

fn tell(ctx: &Ctx, summary: &str, body: &str, icon: &str) {
    ctx.hub.tell(
        "notify",
        "notify.post",
        json!({"app": "VPN", "summary": summary, "body": body, "icon": icon, "key": "mars-vpn"}),
    );
}

fn told(ctx: &Ctx, by: ChosenBy, outcome: &Result<Imported, VpnError>) {
    if by == ChosenBy::TheCaller {
        return;
    }
    match outcome {
        Ok(imported) => {
            if let Some(skipped) = imported.skipped_text() {
                tell(ctx, &servers(imported.names.len()), &skipped, ICON);
            }
        }
        Err(VpnError::Cancelled) => {}
        Err(e) => tell(
            ctx,
            "Couldn't add VPN servers",
            &e.to_string(),
            ICON_WARNING,
        ),
    }
}

pub(super) fn import_chosen(ctx: &Ctx, paths: &Paths, cmd: Cmd) {
    let given = given_paths(&cmd.args);
    let (ctx, paths) = (ctx.clone(), paths.clone());
    ctx.clone().spawn(async move {
        let (chosen, by) = match given {
            Some(given) => (given, ChosenBy::TheCaller),
            None => match chosen_in_the_portal().await {
                Ok(chosen) => (chosen, ChosenBy::TheChooser),
                Err(e) => return cmd.reply.err(e),
            },
        };
        if chosen.is_empty() && by == ChosenBy::TheChooser {
            return cmd.reply.ok(json!({"added": 0, "skipped": null}));
        }
        let outcome = tokio::task::spawn_blocking(move || import::import(&paths, &chosen))
            .await
            .unwrap_or_else(|e| Err(VpnError::Io(std::io::Error::other(e))));
        told(&ctx, by, &outcome);
        match outcome {
            Ok(imported) => cmd.reply.ok(json!({
                "added": imported.names.len(),
                "message": servers(imported.names.len()),
                "skipped": imported.skipped_text(),
            })),
            Err(e) => cmd.reply.err(CmdError::new("failed", e.to_string())),
        }
    });
}
