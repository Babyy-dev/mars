use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::task;
use tokio::time::Instant;

use super::capture_folder::CaptureFolder;
use super::capturing;
use super::clip::Clip;
use super::conf_file;
use super::knob::{self, FPS_CHOICES};
use super::loopback_users::{self, Holder};
use super::picture::Picture;
use super::presets::{NATURAL, Preset, Presets};
use super::stream_state::{self, Source, StreamState};
use super::usage::{Sample, Usage};
use crate::module::Ctx;
use crate::modules::hypr;
use crate::modules::theme::settings_file::CameraSetting;
use crate::modules::theme::trial::SettingsFiles;
use crate::util;
use crate::util::state_file_watch::StateFileWatch;

pub(super) const TOPIC: &str = "camera";
const SAMPLE_EVERY: Duration = Duration::from_secs(2);

pub(super) struct Runner {
    pub ctx: Ctx,
    pub files: SettingsFiles,
    pub conf: PathBuf,
    pub root: PathBuf,
    ticks_per_second: u64,
    pub chosen: Option<String>,
    pub picture: Picture,
    pub mirror: bool,
    pub presets: Presets,
    pub stream: StreamState,
    pub captures: CaptureFolder,
    pub clip: Option<Clip>,
    apps: Vec<String>,
    usage: Option<Usage>,
    last_sample: Option<Sample>,
    next_sample_at: Option<Instant>,
}

fn system_root() -> PathBuf {
    std::env::var_os("MARS_SYSROOT")
        .filter(|root| !root.is_empty())
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

struct Look {
    sample: Option<Sample>,
    holders: Vec<Holder>,
}

impl Runner {
    pub(super) async fn start(ctx: Ctx) -> anyhow::Result<Runner> {
        let files = SettingsFiles::of(&ctx.opts.dir);
        let read = files.clone();
        let setting = task::spawn_blocking(move || read.in_effect_or_default().camera).await?;
        let mut runner = Runner {
            ctx,
            files,
            conf: conf_file::path(),
            root: system_root(),
            ticks_per_second: rustix::param::clock_ticks_per_second(),
            chosen: None,
            picture: Picture::default(),
            mirror: false,
            presets: Presets::default(),
            stream: StreamState::default(),
            captures: CaptureFolder::of_user(),
            clip: None,
            apps: Vec::new(),
            usage: None,
            last_sample: None,
            next_sample_at: None,
        };
        runner.take_setting(&setting);
        if runner.ctx.acting().is_ok() {
            runner.conf_written_at_start().await?;
            runner.unfinished_clips_removed().await?;
        }
        Ok(runner)
    }

    async fn unfinished_clips_removed(&self) -> anyhow::Result<()> {
        let captures = self.captures.clone();
        if let Err(error) = task::spawn_blocking(move || captures.unfinished_removed()).await? {
            log::warn!("camera: {error}");
        }
        Ok(())
    }

    async fn conf_written_at_start(&self) -> anyhow::Result<()> {
        let conf = self.conf.clone();
        let text = self.picture.conf_text(self.mirror);
        let written = task::spawn_blocking(move || conf_file::written_if_changed(&conf, &text));
        if let Err(error) = written.await? {
            log::warn!("camera: {}: {error}", self.conf.display());
        }
        Ok(())
    }

    pub(super) fn take_setting(&mut self, setting: &CameraSetting) {
        self.chosen.clone_from(&setting.preset);
        self.picture = Picture::from_numbers(&setting.values, setting.fps);
        self.mirror = setting.mirror;
        self.presets = Presets::from_setting(setting);
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        let mut watch = StateFileWatch::new(stream_state::folder(), stream_state::FILE)?;
        self.stream_changed(watch.folder()).await?;
        loop {
            tokio::select! {
                cmd = self.ctx.cmd() => self.command(cmd).await,
                changed = watch.changed() => {
                    changed?;
                    self.stream_changed(watch.folder()).await?;
                }
                () = util::sleep_until(self.next_sample_at) => self.sampled().await?,
                exit = capturing::clip_exit(self.clip.as_mut()) => self.clip_ended_itself(exit).await,
            }
        }
    }

    async fn stream_changed(&mut self, folder: &Path) -> anyhow::Result<()> {
        let folder = folder.to_path_buf();
        self.stream = task::spawn_blocking(move || StreamState::read(&folder)).await?;
        self.clip_dropped_unless_watched().await;
        let running = self.stream.stream.filter(|_| self.stream.on);
        let same_stream = self.last_sample.as_ref().map(Sample::pid) == running;
        let look = self.looked(running).await?;
        if !same_stream {
            self.last_sample = look.sample;
            self.usage = None;
            self.next_sample_at = running.map(|_| Instant::now() + SAMPLE_EVERY);
        }
        self.apps = self.app_names(look.holders).await?;
        self.publish();
        Ok(())
    }

    async fn sampled(&mut self) -> anyhow::Result<()> {
        let running = self.stream.stream.filter(|_| self.stream.on);
        let look = self.looked(running).await?;
        match (look.sample, self.last_sample.take()) {
            (Some(now), Some(earlier)) if now.pid() == earlier.pid() => {
                self.usage = Some(now.usage_since(&earlier, self.ticks_per_second));
                self.last_sample = Some(now);
            }
            (sample, _) => {
                self.usage = None;
                self.last_sample = sample;
            }
        }
        self.next_sample_at = running.map(|_| Instant::now() + SAMPLE_EVERY);
        self.apps = self.app_names(look.holders).await?;
        self.publish();
        Ok(())
    }

    async fn looked(&self, stream: Option<u32>) -> anyhow::Result<Look> {
        let root = self.root.clone();
        let capturing = self.clip.as_ref().and_then(Clip::pid);
        let look = task::spawn_blocking(move || Look {
            sample: stream.and_then(|pid| Sample::of_stream(&root, pid)),
            holders: loopback_users::holders(&root, capturing),
        });
        Ok(look.await?)
    }

    async fn app_names(&self, holders: Vec<Holder>) -> anyhow::Result<Vec<String>> {
        if holders.is_empty() {
            return Ok(Vec::new());
        }
        let windows = match hypr::query("clients").await {
            Ok(Value::Array(windows)) => windows,
            Ok(_) | Err(_) => Vec::new(),
        };
        let names = task::spawn_blocking(move || loopback_users::app_names(&holders, &windows));
        Ok(names.await?)
    }

    fn shown_preset(&self) -> (Option<String>, bool) {
        let chosen = self.chosen.as_deref().unwrap_or(NATURAL);
        if let Some(preset) = self.presets.named(chosen) {
            let edited = preset.picture != self.picture;
            return (Some(preset.name), edited);
        }
        let matching = self
            .presets
            .arranged()
            .into_iter()
            .find(|preset| preset.picture == self.picture);
        match matching {
            Some(preset) => (Some(preset.name), false),
            None => (None, true),
        }
    }

    pub(super) fn publish(&self) {
        let (preset, edited) = self.shown_preset();
        let presets: Vec<Value> = self
            .presets
            .arranged()
            .iter()
            .map(Preset::to_json)
            .collect();
        self.ctx.state(
            TOPIC,
            json!({
                "on": self.stream.on,
                "source": self.stream.source.map(Source::as_str),
                "apps": self.apps,
                "preview": self.stream.preview,
                "switched_off": self.stream.switched_off,
                "recording": self.clip.is_some(),
                "preset": preset,
                "edited": edited,
                "values": self.picture.values_json(),
                "fps": self.picture.fps,
                "mirror": self.mirror,
                "presets": presets,
                "ranges": knob::ranges_json(),
                "fps_choices": FPS_CHOICES,
                "usage": self.usage.map(Usage::to_json),
            }),
        );
    }
}
