use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::task::JoinSet;

use super::catalog::{Catalog, Font};
use super::choosing;
use super::font_kind::FontKind;
use super::install_error::InstallError;
use super::installing::{self, Installed, Job, Wanted};
use super::text_size::TextSize;
use crate::mailbox::{CmdError, Reply};
use crate::module::Ctx;
use crate::modules::settings::SettingsWindow;
use crate::modules::theme::schemes;
use crate::modules::theme::settings_file::{Entry, FONT_SIZE, FONTS, FontsSetting};
use crate::modules::theme::trial::{Mode, SettingsFiles};
use crate::util::fontconfig;
use crate::util::inotify::{Inotify, dir_changes};

const CATALOG_FILE: &str = "fonts.toml";
const CATALOG_SETTLE: Duration = Duration::from_millis(40);

#[derive(Clone, Copy)]
pub(super) enum Answer {
    Done,
    Family,
}

pub(super) struct Change {
    pub kind: FontKind,
    pub wanted: Wanted,
    pub answer: Answer,
    pub reply: Reply,
}

enum Outcome {
    NotInstalled(CmdError),
    Installed {
        installed: Installed,
        applied: Result<(), CmdError>,
    },
}

struct Finished {
    kind: FontKind,
    answer: Answer,
    reply: Reply,
    outcome: Outcome,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Preview {
    pub size: TextSize,
    pub generation: u64,
}

pub(super) struct Chosen {
    pub kind: FontKind,
    pub reply: Reply,
    pub file: Result<Option<PathBuf>, CmdError>,
}

pub(super) struct Runner {
    pub ctx: Ctx,
    catalog_file: Option<PathBuf>,
    pub catalog: Catalog,
    fonts_folder: PathBuf,
    settings: SettingsFiles,
    setting: FontsSetting,
    preview: Option<Preview>,
    uprights: BTreeMap<FontKind, PathBuf>,
    busy: Option<FontKind>,
    waiting: VecDeque<Change>,
    installing: JoinSet<Finished>,
    pub choosing: JoinSet<Chosen>,
}

fn catalog_read(file: &Path) -> Option<Catalog> {
    Catalog::read(file)
        .inspect_err(|error| log::warn!("the font catalog: {error}"))
        .ok()
}

#[must_use]
pub(super) fn placed_uprights(
    fonts_folder: &Path,
    setting: &FontsSetting,
    catalog: &Catalog,
) -> BTreeMap<FontKind, PathBuf> {
    FontKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let choice = kind.chosen(setting)?;
            let catalog_upright = catalog.font(kind, &choice.id).and_then(Font::upright_name);
            let upright = installing::placed_upright(
                &installing::kind_folder(fonts_folder, kind),
                choice,
                catalog_upright,
            )?;
            Some((kind, upright))
        })
        .collect()
}

impl Runner {
    pub(super) async fn start(ctx: Ctx) -> anyhow::Result<Runner> {
        let catalog_file = schemes::source_dir().map(|theme| theme.join(CATALOG_FILE));
        let settings = SettingsFiles::of(&ctx.opts.dir);
        let fonts_folder = installing::fonts_folder();
        let read_file = catalog_file.clone();
        let read_settings = settings.clone();
        let read_folder = fonts_folder.clone();
        let (catalog, setting, uprights) = tokio::task::spawn_blocking(move || {
            let catalog = read_file
                .as_deref()
                .and_then(catalog_read)
                .unwrap_or_default();
            let setting = read_settings.in_effect_or_default().fonts;
            let uprights = placed_uprights(&read_folder, &setting, &catalog);
            (catalog, setting, uprights)
        })
        .await?;
        let runner = Runner {
            ctx,
            catalog_file,
            catalog,
            fonts_folder,
            settings,
            setting,
            preview: None,
            uprights,
            busy: None,
            waiting: VecDeque::new(),
            installing: JoinSet::new(),
            choosing: JoinSet::new(),
        };
        runner.publish_catalog();
        runner.publish();
        Ok(runner)
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        let inotify = Inotify::new()?;
        let catalog_watch = self
            .catalog_file
            .as_deref()
            .and_then(Path::parent)
            .and_then(|folder| {
                inotify
                    .add(folder, dir_changes())
                    .inspect_err(|error| log::warn!("{}: {error}", folder.display()))
                    .ok()
            });
        let mut settings_window = SettingsWindow::followed(&self.ctx.hub);
        loop {
            tokio::select! {
                cmd = self.ctx.cmd() => self.command(cmd).await,
                () = settings_window.left_over() => self.preview_left_over(),
                Some(finished) = self.installing.join_next(), if !self.installing.is_empty() => {
                    match finished {
                        Ok(finished) => self.finished(finished),
                        Err(error) => {
                            log::warn!("installing a font: {error}");
                            self.busy = None;
                            self.publish();
                            self.start_next();
                        }
                    }
                }
                Some(chosen) = self.choosing.join_next(), if !self.choosing.is_empty() => {
                    match chosen {
                        Ok(chosen) => self.chosen(chosen),
                        Err(error) => log::warn!("choosing a font file: {error}"),
                    }
                }
                events = inotify.events() => {
                    let events = events?;
                    let catalog_touched = events.iter().any(|event| {
                        Some(event.wd) == catalog_watch && event.name_text() == Some(CATALOG_FILE)
                    });
                    if catalog_touched {
                        tokio::time::sleep(CATALOG_SETTLE).await;
                        self.catalog_changed().await;
                    }
                }
            }
        }
    }

    async fn catalog_changed(&mut self) {
        let Some(file) = self.catalog_file.clone() else {
            return;
        };
        match tokio::task::spawn_blocking(move || catalog_read(&file)).await {
            Ok(Some(catalog)) => self.catalog = catalog,
            Ok(None) => return,
            Err(error) => return log::warn!("reading the font catalog: {error}"),
        }
        self.publish_catalog();
        self.publish();
    }

    pub(super) fn queued(&mut self, change: Change) {
        self.waiting.push_back(change);
        self.start_next();
    }

    fn start_next(&mut self) {
        if !self.installing.is_empty() {
            return;
        }
        let Some(change) = self.waiting.pop_front() else {
            return;
        };
        self.busy = Some(change.kind);
        self.publish();
        let job = Job {
            folder: installing::kind_folder(&self.fonts_folder, change.kind),
            kind: change.kind,
            settings: self.settings.clone(),
            wanted: change.wanted,
        };
        let fonts_folder = self.fonts_folder.clone();
        let ctx = self.ctx.clone();
        self.installing.spawn(async move {
            let outcome = match installing::installed(job).await {
                Ok(installed) => Outcome::Installed {
                    installed,
                    applied: applied(&fonts_folder, &ctx).await,
                },
                Err(error) => Outcome::NotInstalled(error.into()),
            };
            Finished {
                kind: change.kind,
                answer: change.answer,
                reply: change.reply,
                outcome,
            }
        });
    }

    fn finished(&mut self, finished: Finished) {
        self.busy = None;
        let answer = match finished.outcome {
            Outcome::NotInstalled(error) => {
                log::info!("fonts: {}", error.msg);
                Err(error)
            }
            Outcome::Installed { installed, applied } => {
                let family = installed
                    .choice
                    .as_ref()
                    .map(|choice| choice.family.clone());
                finished
                    .kind
                    .set_chosen(&mut self.setting, installed.choice);
                match installed.upright {
                    Some(upright) => self.uprights.insert(finished.kind, upright),
                    None => self.uprights.remove(&finished.kind),
                };
                applied.map(|()| match finished.answer {
                    Answer::Done => json!({}),
                    Answer::Family => json!({"family": family}),
                })
            }
        };
        self.publish();
        finished.reply.send(answer);
        self.start_next();
    }

    fn chosen(&mut self, chosen: Chosen) {
        match chosen.file {
            Ok(Some(file)) => self.queued(Change {
                kind: chosen.kind,
                wanted: Wanted::Picked(file),
                answer: Answer::Family,
                reply: chosen.reply,
            }),
            Ok(None) => chosen.reply.ok(json!({"cancelled": true})),
            Err(error) => chosen.reply.err(error),
        }
    }

    pub(super) fn start_choosing(&mut self, kind: FontKind, reply: Reply) {
        let hub = self.ctx.hub.clone();
        self.choosing.spawn(async move {
            Chosen {
                kind,
                reply,
                file: choosing::file_chosen(hub).await,
            }
        });
    }

    fn publish_catalog(&self) {
        self.ctx.state("fonts.catalog", self.catalog.listing());
    }

    fn applied_json(&self, kind: FontKind) -> Value {
        if let Some(choice) = kind.chosen(&self.setting) {
            return json!({
                "id": choice.id,
                "family": choice.family,
                "file": self.uprights.get(&kind),
            });
        }
        let default = self.catalog.default_font(kind);
        json!({
            "id": default.map(|font| &font.id),
            "family": default.map(|font| &font.family),
            "file": null,
        })
    }

    pub(super) async fn size_saved(&mut self, size: TextSize) -> Result<(), CmdError> {
        let entry = if size.is_default() {
            Entry::Absent
        } else {
            Entry::Number(size.factor())
        };
        let settings = self.settings.clone();
        let written = tokio::task::spawn_blocking(move || {
            settings.written(Mode::Save, FONTS, &[(FONT_SIZE, entry)])
        })
        .await
        .map_err(|error| CmdError::new("internal", error.to_string()))?
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
        self.setting.size = written.fonts.size;
        self.preview = None;
        self.publish();
        Ok(())
    }

    pub(super) fn previewed(&mut self, preview: Preview) {
        if self.preview != Some(preview) {
            self.preview = Some(preview);
            self.publish();
        }
    }

    pub(super) fn preview_ended(&mut self) {
        if self.preview.take().is_some() {
            self.publish();
        }
    }

    fn preview_left_over(&mut self) {
        let open = SettingsWindow::open_generation(&self.ctx.hub);
        if self
            .preview
            .is_some_and(|preview| Some(preview.generation) != open)
        {
            self.preview_ended();
        }
    }

    fn publish(&self) {
        let saved = self.setting.size;
        self.ctx.state(
            "fonts",
            json!({
                "text": self.applied_json(FontKind::Text),
                "code": self.applied_json(FontKind::Code),
                "busy": self.busy.map(FontKind::as_str),
                "size": TextSize::state(saved, self.preview.map_or(saved, |preview| preview.size)),
            }),
        );
    }
}

async fn applied(fonts_folder: &Path, ctx: &Ctx) -> Result<(), CmdError> {
    fontconfig::cache_refreshed(fonts_folder)
        .await
        .map_err(InstallError::Cache)?;
    let asked = ctx.hub.ask("theme.apply", json!({})).await;
    asked.map_err(|_| CmdError::unavailable("the theme is restarting".into()))??;
    Ok(())
}
