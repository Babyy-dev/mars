mod applying;
mod choosing;
mod colors;
pub(in crate::modules) mod mars_theme;
mod rendering;
pub(in crate::modules) mod schemes;
pub(in crate::modules) mod settings_file;
pub(in crate::modules) mod trial;
mod trying;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, DEFAULT_COMMAND_TIMEOUT, Module};
use crate::util::inotify::{Event, Inotify, dir_changes};
use crate::util::xdg;
use applying::Applier;
use choosing::Setting;
use trial::{Mode, SettingsFiles, TRIAL_FILE};

const COLORS_FILE: &str = "colors.css";
const SETTLE: Duration = Duration::from_millis(40);
const MISSING_RETRY: Duration = Duration::from_secs(30);
const APPLY_TIMEOUT: Duration = Duration::from_mins(3);

pub(super) struct Theme;

impl Module for Theme {
    fn id(&self) -> &'static str {
        "theme"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("theme".into(), Kind::State),
            ("theme.schemes".into(), Kind::State),
        ]
    }

    fn timeout(&self, verb: &str) -> Option<Duration> {
        Some(match verb {
            "theme.apply" | "theme.try" | "theme.set" => APPLY_TIMEOUT,
            _ => DEFAULT_COMMAND_TIMEOUT,
        })
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let source: Option<Arc<Path>> = schemes::source_dir().map(Arc::from);
            let colors_dir = theme_dir();
            let inotify = Inotify::new()?;
            let mut colors_watch = inotify.add(&colors_dir, dir_changes()).ok();
            let source_watches = SourceWatches::added(&inotify, source.as_deref());
            let mut tasks = JoinSet::new();
            let applier = Applier::started(&mut tasks, ctx.clone(), source.clone());
            let mut applying = applier.busy();
            let files = SettingsFiles::of(&ctx.opts.dir);
            let trial_watch = inotify.add(&ctx.opts.dir, dir_changes())?;
            let mut shown = Shown::default();
            shown.reread(&ctx, source.as_deref(), &files).await;
            publish_schemes(&ctx, source.as_deref()).await;
            loop {
                tokio::select! {
                    events = inotify.events() => {
                        let events = events?;
                        let colors_changed = colors_watch.is_some_and(|watch| touches(&events, watch, COLORS_FILE));
                        let schemes_changed = source_watches.see_change(&events);
                        if colors_changed || schemes_changed {
                            tokio::time::sleep(SETTLE).await;
                        }
                        if colors_changed && !*applying.borrow() {
                            shown.reread(&ctx, source.as_deref(), &files).await;
                            ctx.hub.tell("portal", "portal.pulse", json!({}));
                        }
                        if schemes_changed {
                            publish_schemes(&ctx, source.as_deref()).await;
                        }
                        if touches(&events, trial_watch, TRIAL_FILE) {
                            let mut setting = Setting { ctx: &ctx, source: source.as_deref(), files: &files, applier: &applier, shown: &mut shown, tasks: &mut tasks };
                            setting.shown_now().await;
                        }
                    }
                    Some(ended) = tasks.join_next() => {
                        if let Err(error) = ended {
                            log::warn!("a theme task: {error}");
                        }
                    }
                    changed = applying.changed() => {
                        changed?;
                        if !*applying.borrow_and_update() {
                            shown.reread(&ctx, source.as_deref(), &files).await;
                        }
                    }
                    () = tokio::time::sleep(MISSING_RETRY), if colors_watch.is_none() => {
                        colors_watch = inotify.add(&colors_dir, dir_changes()).ok();
                        if colors_watch.is_some() {
                            shown.reread(&ctx, source.as_deref(), &files).await;
                        }
                    }
                    cmd = ctx.cmd() => {
                        let setting = Setting { ctx: &ctx, source: source.as_deref(), files: &files, applier: &applier, shown: &mut shown, tasks: &mut tasks };
                        handle(setting, cmd).await;
                    }
                }
            }
        })
    }
}

async fn handle(setting: Setting<'_>, cmd: Cmd) {
    match cmd.verb.as_str() {
        "theme.set" => setting.set(cmd, Mode::Save).await,
        "theme.try" => setting.set(cmd, Mode::Try).await,
        "theme.preview" => choosing::preview(cmd, setting.source, setting.files).await,
        "settings.save" => setting.save(cmd).await,
        "settings.revert" => setting.revert(cmd).await,
        "theme.apply" if cmd.from.role.is_none() => setting.applier.request(Some(cmd.reply)),
        "theme.apply" => cmd.reply.err(CmdError::denied(
            "theme.apply is core's own (the wallpaper asks it)".into(),
        )),
        verb => {
            let error = CmdError::unknown(format!("no command {verb}"));
            cmd.reply.err(error);
        }
    }
}

#[derive(Default)]
pub(super) struct Shown {
    without_mtime: Option<Value>,
}

impl Shown {
    fn publish(&mut self, ctx: &Ctx, state: Value) {
        let mut without_mtime = state.clone();
        if let Some(fields) = without_mtime.as_object_mut() {
            fields.remove("mtime");
        }
        if self.without_mtime.as_ref() == Some(&without_mtime) {
            return;
        }
        self.without_mtime = Some(without_mtime);
        ctx.state("theme", state);
    }

    async fn reread(&mut self, ctx: &Ctx, source: Option<&Path>, files: &SettingsFiles) {
        let source = source.map(Path::to_path_buf);
        let files = files.clone();
        let read = tokio::task::spawn_blocking(move || {
            let file = theme_dir().join(COLORS_FILE);
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let mut state = colors::colors_state(&text, colors::file_mtime(&file));
            let settings = files.in_effect_or_default();
            state["scheme"] = json!(schemes::chosen_scheme(source.as_deref(), &settings.theme));
            state["accent"] = json!(schemes::shown_accent(&settings.theme));
            state["trying"] = json!(files.trying());
            state
        })
        .await;
        match read {
            Ok(state) => self.publish(ctx, state),
            Err(error) => log::warn!("reading the theme: {error}"),
        }
    }
}

struct SourceWatches {
    source: Option<i32>,
    schemes: Option<i32>,
}

impl SourceWatches {
    fn added(inotify: &Inotify, source: Option<&Path>) -> SourceWatches {
        let Some(source) = source else {
            log::warn!("no theme folder: neither MARS_DOTFILES nor mars-theme's repo is there");
            return SourceWatches {
                source: None,
                schemes: None,
            };
        };
        let watch = |folder: &Path| {
            inotify
                .add(folder, dir_changes())
                .inspect_err(|error| log::warn!("{}: {error}", folder.display()))
                .ok()
        };
        SourceWatches {
            source: watch(source),
            schemes: watch(&schemes::schemes_dir(source)),
        }
    }

    fn see_change(&self, events: &[Event]) -> bool {
        let in_schemes = self
            .schemes
            .is_some_and(|watch| events.iter().any(|event| event.wd == watch));
        let base = self
            .source
            .is_some_and(|watch| touches(events, watch, schemes::BASE_FILE));
        in_schemes || base
    }
}

fn touches(events: &[Event], watch: i32, name: &str) -> bool {
    events
        .iter()
        .any(|event| event.wd == watch && event.name.as_deref() == Some(name))
}

#[must_use]
pub(in crate::modules) fn theme_dir() -> PathBuf {
    xdg::dir("XDG_CONFIG_HOME", ".config").join("mars/theme")
}

async fn publish_schemes(ctx: &Ctx, source: Option<&Path>) {
    let Some(source) = source.map(Path::to_path_buf) else {
        ctx.state("theme.schemes", json!({"schemes": [], "recolour": []}));
        return;
    };
    match tokio::task::spawn_blocking(move || schemes::listing(&source)).await {
        Ok(listing) => ctx.state("theme.schemes", listing),
        Err(error) => log::warn!("listing the schemes: {error}"),
    }
}
