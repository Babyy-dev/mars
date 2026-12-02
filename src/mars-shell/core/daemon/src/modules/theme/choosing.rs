use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tokio::task::JoinSet;

use super::applying::Applier;
use super::settings_file::{self, Entry, ThemeChoice};
use super::trial::{Mode, SettingsFiles};
use super::{Shown, colors, rendering, schemes};
use crate::args;
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::modules::wallpaper::following;
use crate::util::now_ms;

const THEME_TABLE: &str = "theme";

struct Choice {
    scheme: Option<String>,
    accent: Option<String>,
}

fn choice_of(args: &Value, source: &Path) -> Result<Choice, CmdError> {
    let choice = Choice {
        scheme: args::optional_text(args, "scheme")?.map(String::from),
        accent: args::optional_text(args, "accent")?.map(String::from),
    };
    if choice.scheme.is_none() && choice.accent.is_none() {
        return Err(CmdError::bad_request("scheme or accent: a string".into()));
    }
    if let Some(scheme) = &choice.scheme {
        let file = schemes::schemes_dir(source).join(format!("{scheme}.toml"));
        if !schemes::is_scheme_id(scheme) || !file.is_file() {
            return Err(CmdError::not_found(format!("No scheme {scheme}")));
        }
    }
    if let Some(accent) = &choice.accent
        && !accent.is_empty()
        && !schemes::is_role(accent)
    {
        return Err(CmdError::bad_request(format!(
            "accent: {accent} isn't a colour role"
        )));
    }
    Ok(choice)
}

fn accent_entry(accent: String) -> Entry {
    if accent.is_empty() || accent == schemes::ACCENT {
        Entry::Absent
    } else {
        Entry::Text(accent)
    }
}

async fn written(files: &SettingsFiles, mode: Mode, choice: Choice) -> Result<(), CmdError> {
    let mut entries = Vec::new();
    if let Some(scheme) = choice.scheme {
        entries.push(("scheme", Entry::Text(scheme)));
    }
    if let Some(accent) = choice.accent {
        entries.push(("accent", accent_entry(accent)));
    }
    let files = files.clone();
    tokio::task::spawn_blocking(move || files.written(mode, THEME_TABLE, &entries))
        .await
        .map_err(|error| CmdError::new("internal", error.to_string()))?
        .map(drop)
        .map_err(|error| CmdError::new("failed", error.to_string()))
}

pub(super) fn choice_shown(state: &mut Value, source: Option<&Path>, theme: &ThemeChoice) {
    let palette = source.and_then(|source| {
        schemes::palette_of(source, theme)
            .inspect_err(|error| log::warn!("a scheme's palette: {error}"))
            .ok()
    });
    state["scheme"] = json!(schemes::chosen_scheme(source, theme));
    state["accent"] = json!(schemes::shown_accent(theme));
    state["palette"] = json!(palette);
}

pub(super) fn trial_shown(state: &mut Value, source: Option<&Path>, files: &SettingsFiles) {
    let trying = files.trying();
    state["trying"] = json!(trying);
    state["saved"] = match source {
        Some(source) if trying => saved_look(source, files),
        _ => Value::Null,
    };
}

fn saved_look(source: &Path, files: &SettingsFiles) -> Value {
    let saved = settings_file::settings_or_default(&files.saved).theme;
    match rendering::colors_css(source, &saved) {
        Ok(text) => {
            let mut look = colors::colours_shown(&text);
            choice_shown(&mut look, Some(source), &saved);
            look
        }
        Err(error) => {
            log::warn!("the saved colours: {error}");
            Value::Null
        }
    }
}

pub(super) async fn expected_state(source: &Path, files: &SettingsFiles) -> Option<Value> {
    let source = source.to_path_buf();
    let files = files.clone();
    let rendered = tokio::task::spawn_blocking(move || {
        let settings = files.in_effect_or_default();
        let text = rendering::colors_css(&source, &settings.theme)?;
        let mut state = colors::colors_state(&text, now_ms());
        choice_shown(&mut state, Some(&source), &settings.theme);
        trial_shown(&mut state, Some(&source), &files);
        Ok::<Value, schemes::SchemeError>(state)
    })
    .await;
    match rendered {
        Ok(Ok(state)) => Some(state),
        Ok(Err(error)) => {
            log::warn!("the new colours wait for mars-theme: {error}");
            None
        }
        Err(error) => {
            log::warn!("rendering the new colours: {error}");
            None
        }
    }
}

pub(super) struct Setting<'run> {
    pub ctx: &'run Ctx,
    pub source: Option<&'run Path>,
    pub files: &'run SettingsFiles,
    pub applier: &'run Applier,
    pub shown: &'run mut Shown,
    pub tasks: &'run mut JoinSet<()>,
}

impl Setting<'_> {
    pub(super) fn the_source(&self) -> Result<&Path, CmdError> {
        self.source
            .ok_or_else(|| CmdError::unavailable("the theme folder isn't there".into()))
    }

    pub(super) async fn shown_now(&mut self) {
        let Some(source) = self.source else { return };
        if let Some(state) = expected_state(source, self.files).await {
            self.shown.publish(self.ctx, state);
        }
    }

    async fn chosen(&mut self, args: &Value, mode: Mode) -> Result<(), CmdError> {
        self.ctx.acting()?;
        let choice = choice_of(args, self.the_source()?)?;
        written(self.files, mode, choice).await?;
        self.shown_now().await;
        Ok(())
    }

    pub(super) async fn set(mut self, cmd: Cmd, mode: Mode) {
        let with_wallpaper = match cmd.args.get("wallpaper") {
            None | Some(Value::Null | Value::Bool(false)) => false,
            Some(Value::Bool(true)) => true,
            Some(_) => {
                let error = CmdError::bad_request("wallpaper: true or false".into());
                return cmd.reply.err(error);
            }
        };
        if let Err(error) = self.chosen(&cmd.args, mode).await {
            return cmd.reply.err(error);
        }
        if !with_wallpaper {
            self.applier.request(None);
            return cmd.reply.ok(json!({}));
        }
        let scheme = self.scheme_in_effect().await;
        let follow = WallpaperFollow {
            ctx: self.ctx.clone(),
            applier: self.applier.clone(),
            files: self.files.clone(),
            scheme,
            mode,
        };
        self.tasks.spawn(follow.picked_then_applied(cmd));
    }

    async fn scheme_in_effect(&self) -> String {
        let files = self.files.clone();
        let source = self.source.map(Path::to_path_buf);
        tokio::task::spawn_blocking(move || {
            schemes::chosen_scheme(source.as_deref(), &files.in_effect_or_default().theme)
        })
        .await
        .unwrap_or_default()
    }
}

struct WallpaperFollow {
    ctx: Ctx,
    applier: Applier,
    files: SettingsFiles,
    scheme: String,
    mode: Mode,
}

impl WallpaperFollow {
    async fn picked_then_applied(self, cmd: Cmd) {
        let asked = json!({"scheme": self.scheme, "try": self.mode == Mode::Try});
        let (outcome, replaced) = match self.ctx.hub.ask("wallpaper.for_scheme", asked).await {
            Ok(Ok(answer)) => (
                answer["wallpaper"].as_str().unwrap_or("kept").to_string(),
                answer["replaced"]
                    .as_array()
                    .map(|files| {
                        files
                            .iter()
                            .filter_map(Value::as_str)
                            .map(PathBuf::from)
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            Ok(Err(error)) => {
                log::info!("no wallpaper for {}: {}", self.scheme, error.msg);
                ("unavailable".to_string(), Vec::new())
            }
            Err(_) => ("unavailable".to_string(), Vec::new()),
        };
        let (reply, applied) = Reply::local();
        self.applier.request(Some(reply));
        cmd.reply.ok(json!({"wallpaper": outcome}));
        if matches!(applied.await, Ok(Ok(_))) {
            for old in replaced {
                following::removed_if_unused(&self.files, &old).await;
            }
        }
        self.ctx
            .hub
            .tell("wallpaper", "wallpaper.reread", json!({}));
    }
}
