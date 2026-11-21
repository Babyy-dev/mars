use std::path::PathBuf;
use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::{Value, json};

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::modules::hypr::socket;
use crate::modules::theme::settings_file::{
    Entry, FOCUS_FOLLOWS_POINTER, PRESS, SPACING, WINDOWS, WindowsSetting,
};
use crate::modules::theme::trial::{Mode, SettingsFiles};
use crate::util::xdg;

const TOPIC: &str = "windows";
const SWITCHES: [&str; 2] = [PRESS, FOCUS_FOLLOWS_POINTER];
const SPACINGS: [&str; 3] = ["none", "compact", "roomy"];
const DEFAULT_SPACING: &str = "compact";
const PRESS_OPTION: &str = "getoption plugin:mars_press:enabled";
const INNER_GAP_OPTION: &str = "getoption general:gaps_in";
const OUTER_GAP_OPTION: &str = "getoption general:gaps_out";
const CHOICES_FILE: &str = "window-choices.lua";
const EVAL_TIMEOUT: Duration = Duration::from_secs(1);

pub(super) struct Windows;

impl Module for Windows {
    fn id(&self) -> &'static str {
        "windows"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![(TOPIC.into(), Kind::State)]
    }

    fn latest_key(&self, _verb: &str, _args: &Value) -> Option<String> {
        None
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let files = SettingsFiles::of(&ctx.opts.dir);
            let saved = files.clone();
            let chosen =
                tokio::task::spawn_blocking(move || saved.in_effect_or_default().windows).await?;
            let mut windows = Choices { files, chosen };
            windows.publish(&ctx).await;
            loop {
                let cmd = ctx.cmd().await;
                match cmd.verb.as_str() {
                    "windows.set" => windows.set(&ctx, cmd).await,
                    verb => cmd
                        .reply
                        .err(CmdError::unknown(format!("no command {verb}"))),
                }
            }
        })
    }
}

struct Choices {
    files: SettingsFiles,
    chosen: WindowsSetting,
}

impl Choices {
    async fn publish(&self, ctx: &Ctx) {
        let (press_option, inner, outer) = tokio::join!(
            socket::query(PRESS_OPTION),
            gap(INNER_GAP_OPTION),
            gap(OUTER_GAP_OPTION)
        );
        ctx.state(
            TOPIC,
            json!({
                "press": { "on": self.chosen.press, "installed": press_option.is_ok() },
                "focus_follows_pointer": self.chosen.focus_follows_pointer,
                "spacing": {
                    "choice": spacing_in_effect(self.chosen.spacing.as_deref()),
                    "inner": inner,
                    "outer": outer,
                },
            }),
        );
    }

    async fn set(&mut self, ctx: &Ctx, cmd: Cmd) {
        let done = self.applied(ctx, &cmd.args).await;
        self.publish(ctx).await;
        cmd.reply.send(done.map(|()| json!({})));
    }

    async fn applied(&mut self, ctx: &Ctx, args: &Value) -> Result<(), CmdError> {
        ctx.acting()?;
        let entries = entries(args)?;
        let files = self.files.clone();
        let settings =
            tokio::task::spawn_blocking(move || files.written(Mode::Save, WINDOWS, &entries))
                .await
                .map_err(|error| CmdError::new("internal", error.to_string()))?
                .map_err(|error| CmdError::new("failed", error.to_string()))?;
        self.chosen = settings.windows;
        let code = format!("dofile([[{}]])", choices_file().display());
        let answer = socket::eval_within(&code, EVAL_TIMEOUT)
            .await
            .map_err(|error| CmdError::new("failed", error.to_string()))?;
        if answer == "ok" {
            Ok(())
        } else {
            Err(CmdError::new("failed", answer))
        }
    }
}

fn entries(args: &Value) -> Result<Vec<(&'static str, Entry)>, CmdError> {
    let mut entries = Vec::new();
    for key in SWITCHES {
        match args.get(key) {
            None => {}
            Some(Value::Bool(on)) => entries.push((key, Entry::Flag(*on))),
            Some(_) => return Err(CmdError::bad_request(format!("{key}: true or false"))),
        }
    }
    if let Some(asked) = args.get(SPACING) {
        let spacing = asked
            .as_str()
            .filter(|name| SPACINGS.contains(name))
            .ok_or_else(|| {
                CmdError::bad_request(format!("{SPACING}: one of {}", SPACINGS.join(", ")))
            })?;
        entries.push((SPACING, Entry::Text(spacing.to_string())));
    }
    if entries.is_empty() {
        return Err(CmdError::bad_request(format!(
            "{}, or {SPACING}",
            SWITCHES.join(", ")
        )));
    }
    Ok(entries)
}

fn spacing_in_effect(saved: Option<&str>) -> &str {
    saved
        .filter(|name| SPACINGS.contains(name))
        .unwrap_or(DEFAULT_SPACING)
}

async fn gap(option: &str) -> Option<i64> {
    let answer = socket::query(option).await.ok()?;
    answer["css"]
        .as_str()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn choices_file() -> PathBuf {
    xdg::dir("XDG_CONFIG_HOME", ".config")
        .join("hypr")
        .join(CHOICES_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_names_switches_or_one_of_the_spacings() {
        let asked = entries(&json!({"focus_follows_pointer": false, "spacing": "roomy"})).unwrap();
        assert_eq!(
            asked,
            [
                (FOCUS_FOLLOWS_POINTER, Entry::Flag(false)),
                (SPACING, Entry::Text("roomy".into()))
            ]
        );
        for wrong in [
            json!({}),
            json!({"press": "off"}),
            json!({"spacing": "huge"}),
            json!({"spacing": 8}),
        ] {
            assert_eq!(entries(&wrong).unwrap_err().code, "bad_request", "{wrong}");
        }
    }

    #[test]
    fn a_spacing_missing_or_unknown_in_the_file_is_compact_as_the_lua_reads_it() {
        assert_eq!(spacing_in_effect(None), "compact");
        assert_eq!(spacing_in_effect(Some("wide")), "compact");
        assert_eq!(spacing_in_effect(Some("none")), "none");
    }
}
