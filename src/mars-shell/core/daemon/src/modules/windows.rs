use std::path::PathBuf;
use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::{Value, json};

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::modules::hypr::socket;
use crate::modules::theme::settings_file::{
    Entry, FOCUS_FOLLOWS_POINTER, PRESS, SPACING, THROW, THROW_CARRY, WINDOWS, WindowsSetting,
};
use crate::modules::theme::trial::{Mode, SettingsFiles};
use crate::util::xdg;

const TOPIC: &str = "windows";
const SWITCHES: [&str; 3] = [PRESS, THROW, FOCUS_FOLLOWS_POINTER];
const SPACINGS: Choice = Choice {
    key: SPACING,
    names: &["none", "compact", "roomy"],
    default: "compact",
};
const CARRIES: Choice = Choice {
    key: THROW_CARRY,
    names: &["short", "medium", "far"],
    default: "medium",
};
const PRESS_OPTION: &str = "getoption plugin:mars_press:enabled";
const THROW_OPTION: &str = "getoption plugin:mars_fling2snap:enabled";
const CARRY_OPTION: &str = "getoption plugin:mars_fling2snap:carry";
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
        let (press_option, throw_option, carry_seconds, inner, outer) = tokio::join!(
            socket::query(PRESS_OPTION),
            socket::query(THROW_OPTION),
            seconds(CARRY_OPTION),
            gap(INNER_GAP_OPTION),
            gap(OUTER_GAP_OPTION)
        );
        ctx.state(
            TOPIC,
            json!({
                "press": { "on": self.chosen.press, "installed": press_option.is_ok() },
                "throw": {
                    "on": self.chosen.throw,
                    "installed": throw_option.is_ok(),
                    "carry": CARRIES.in_effect(self.chosen.throw_carry.as_deref()),
                    "carry_seconds": carry_seconds,
                },
                "focus_follows_pointer": self.chosen.focus_follows_pointer,
                "spacing": {
                    "choice": SPACINGS.in_effect(self.chosen.spacing.as_deref()),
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
    for choice in [SPACINGS, CARRIES] {
        if let Some(asked) = args.get(choice.key) {
            entries.push((choice.key, choice.entry(asked)?));
        }
    }
    if entries.is_empty() {
        return Err(CmdError::bad_request(format!(
            "{}, {SPACING} or {THROW_CARRY}",
            SWITCHES.join(", ")
        )));
    }
    Ok(entries)
}

struct Choice {
    key: &'static str,
    names: &'static [&'static str],
    default: &'static str,
}

impl Choice {
    fn entry(&self, asked: &Value) -> Result<Entry, CmdError> {
        let name = asked
            .as_str()
            .filter(|name| self.names.contains(name))
            .ok_or_else(|| {
                CmdError::bad_request(format!("{}: one of {}", self.key, self.names.join(", ")))
            })?;
        Ok(Entry::Text(name.to_string()))
    }

    fn in_effect<'saved>(&self, saved: Option<&'saved str>) -> &'saved str {
        saved
            .filter(|name| self.names.contains(name))
            .unwrap_or(self.default)
    }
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

async fn seconds(option: &str) -> Option<f64> {
    socket::query(option).await.ok()?["float"].as_f64()
}

fn choices_file() -> PathBuf {
    xdg::config().join("hypr").join(CHOICES_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_names_switches_or_one_of_the_spacings_or_carries() {
        let asked = entries(&json!({"focus_follows_pointer": false, "spacing": "roomy"})).unwrap();
        assert_eq!(
            asked,
            [
                (FOCUS_FOLLOWS_POINTER, Entry::Flag(false)),
                (SPACING, Entry::Text("roomy".into()))
            ]
        );
        for carry in ["short", "medium", "far"] {
            let asked = entries(&json!({"throw_carry": carry})).unwrap();
            assert_eq!(asked, [(THROW_CARRY, Entry::Text(carry.into()))]);
        }
        for wrong in [
            json!({}),
            json!({"press": "off"}),
            json!({"spacing": "huge"}),
            json!({"spacing": 8}),
            json!({"throw_carry": "farther"}),
            json!({"throw_carry": 0.3}),
        ] {
            assert_eq!(entries(&wrong).unwrap_err().code, "bad_request", "{wrong}");
        }
    }

    #[test]
    fn a_spacing_missing_or_unknown_in_the_file_is_compact_as_the_lua_reads_it() {
        assert_eq!(SPACINGS.in_effect(None), "compact");
        assert_eq!(SPACINGS.in_effect(Some("wide")), "compact");
        assert_eq!(SPACINGS.in_effect(Some("none")), "none");
    }

    #[test]
    fn a_carry_missing_or_unknown_in_the_file_is_medium_as_the_lua_reads_it() {
        assert_eq!(CARRIES.in_effect(None), "medium");
        assert_eq!(CARRIES.in_effect(Some("farther")), "medium");
        assert_eq!(CARRIES.in_effect(Some("short")), "short");
        assert_eq!(CARRIES.in_effect(Some("far")), "far");
    }
}
