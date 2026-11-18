use std::collections::BTreeSet;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::json;
use tokio::process::Command;

use super::commands::arg;
use super::{Ev, Reader, account_rows, bridge, chats, look};
use crate::mailbox::{Cmd, CmdError};
use crate::util::send_if_listening;

const LOGOUT_WAIT: Duration = Duration::from_secs(8);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SignIn {
    Phone,
    AppPassword,
    Workspace,
}

pub(super) struct KnownApp {
    pub name: &'static str,
    pub steps: &'static [&'static str],
    pub add_first: &'static str,
    pub add_another: &'static str,
    pub signs_in: SignIn,
}

const LINK_FIRST: &str = "Link it with the app on your phone";
const LINK_ANOTHER: &str = "Link another account with the app on your phone";

pub(super) const KNOWN: [KnownApp; 4] = [
    KnownApp {
        name: "WhatsApp",
        steps: &[
            "Open WhatsApp on your phone",
            "Go to Settings, then Linked devices",
            "Tap Link a device",
            "Point your phone at this code",
        ],
        add_first: LINK_FIRST,
        add_another: LINK_ANOTHER,
        signs_in: SignIn::Phone,
    },
    KnownApp {
        name: "Telegram",
        steps: &[
            "Open Telegram on your phone",
            "Go to Settings, then Devices",
            "Tap Link Desktop Device",
            "Point your phone at this code",
        ],
        add_first: LINK_FIRST,
        add_another: LINK_ANOTHER,
        signs_in: SignIn::Phone,
    },
    KnownApp {
        name: "Gmail",
        steps: &[
            "Turn on 2-Step Verification for your Google account",
            "Make an app password at https://myaccount.google.com/apppasswords",
            "Enter your Gmail address and that app password",
        ],
        add_first: "Sign in with an app password",
        add_another: "Sign in to another account with an app password",
        signs_in: SignIn::AppPassword,
    },
    KnownApp {
        name: "Slack",
        steps: &[
            "Sign in to Slack in Zen (app.slack.com)",
            "Pick the workspace",
        ],
        add_first: "Sign in with your Slack in Zen",
        add_another: "Add another workspace",
        signs_in: SignIn::Workspace,
    },
];

pub(super) fn known_app(service: &str) -> Option<&'static KnownApp> {
    let app = look::app_of(service).name;
    KNOWN.iter().find(|known| known.name == app)
}
pub(super) const NOT_STARTED: &str = "Couldn't start it. Try again.";
pub(super) const NOT_REMOVED: &str = "Couldn't remove it. Try again.";

fn unit(id: &str) -> String {
    format!("mars-inbox@{id}.service")
}

pub(super) fn unit_id(name: &str) -> String {
    name.to_lowercase()
}

pub(super) fn free_unit(app: &str, taken: &BTreeSet<String>) -> String {
    let first = unit_id(app);
    let mut unit = first.clone();
    let mut number = 1;
    while taken.contains(&unit) {
        number += 1;
        unit = format!("{first}{number}");
    }
    unit
}

fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

async fn systemctl(args: &[&str]) -> bool {
    let status = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status()
        .await;
    match status {
        Ok(status) => status.success(),
        Err(error) => {
            log::warn!("inbox: systemctl: {error}");
            false
        }
    }
}

impl Reader {
    pub(super) fn account(&mut self, cmd: Cmd) {
        let removing = cmd.verb == "inbox.account_remove";
        let name = arg(&cmd, if removing { "name" } else { "unit" });
        let id = if removing {
            unit_id(&name)
        } else {
            name.clone()
        };
        if !plain_id(&id) {
            return cmd.reply.err(CmdError::bad_request(format!(
                "{name}: not an account's unit"
            )));
        }
        let signed_in = self
            .daemons
            .get(&name)
            .filter(|d| removing && d.service.state() == chats::CONNECTED)
            .map(|d| d.service.bus.clone());
        if removing {
            self.pending.removing.insert(name.clone());
            self.pending.failed.remove(&name);
        } else {
            if self.pending.adding.contains_key(&id) {
                return cmd.reply.ok(json!({}));
            }
            self.pending.failed.remove(&id);
            self.pending
                .adding
                .insert(id.clone(), Instant::now() + account_rows::ADD_TIMEOUT);
        }
        self.publish_accounts();
        let (conn, tx) = (self.conn.clone(), self.tx.clone());
        self.ctx.spawn(async move {
            let unit = unit(&id);
            let done = if removing {
                if let Some(bus) = signed_in {
                    let logout = bridge::call_json(&conn, &bus, "Logout", &[]);
                    if let Ok(Err(why)) = tokio::time::timeout(LOGOUT_WAIT, logout).await {
                        log::info!("inbox: {name} didn't sign out: {why}");
                    }
                }
                systemctl(&["disable", "--now", &unit]).await
            } else {
                systemctl(&["reset-failed", &unit]).await;
                systemctl(&["enable", "--now", &unit]).await
            };
            send_if_listening(
                &tx,
                Ev::AccountDone {
                    id,
                    name,
                    removing,
                    ok: done,
                },
            );
            match (done, removing) {
                (true, _) => cmd.reply.ok(json!({})),
                (false, false) => cmd.reply.err(CmdError::new("failed", NOT_STARTED.into())),
                (false, true) => cmd.reply.err(CmdError::new("failed", NOT_REMOVED.into())),
            }
        });
    }
}
