use std::path::Path;
use std::path::PathBuf;
use std::time::Instant;

use mars_link_audio::together::Together;
use serde::Deserialize;
use serde::Serialize;

use crate::sound::device::RESTART_AFTER;
use crate::state_files;

const PICK_FILE: &str = "sound.json";
const CONFIG_FILE: &str = "mars-link/together.conf";
const FEWEST_SINKS: usize = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Pick {
    pub(crate) sinks: Vec<String>,
    pub(crate) description: String,
}

impl Pick {
    pub(crate) fn wanted(&self) -> bool {
        self.sinks.len() >= FEWEST_SINKS
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    together: Pick,
}

pub(crate) struct TogetherOutput {
    pub(crate) pick: Pick,
    pub(crate) running: Option<Together>,
    pub(crate) retry_at: Option<Instant>,
    pick_file: PathBuf,
    config_file: PathBuf,
    pipewire_dir: Option<PathBuf>,
}

impl TogetherOutput {
    pub(crate) fn new(state_dir: &Path, runtime_dir: &Path, pipewire_dir: Option<PathBuf>) -> Self {
        let pick_file = state_dir.join(PICK_FILE);
        let pick = state_files::read_json::<Saved>(&pick_file)
            .inspect_err(|error| log::warn!("the together output wasn't read back: {error}"))
            .ok()
            .flatten()
            .unwrap_or_default()
            .together;
        Self {
            pick,
            running: None,
            retry_at: None,
            pick_file,
            config_file: runtime_dir.join(CONFIG_FILE),
            pipewire_dir,
        }
    }

    pub(crate) async fn set(&mut self, pick: Pick) -> Result<(), String> {
        let saved = Saved {
            together: pick.clone(),
        };
        state_files::write_private_json(&self.pick_file, &saved)
            .map_err(|error| format!("the together output wasn't saved: {error}"))?;
        let described_anew = pick.description != self.pick.description;
        self.pick = pick;
        if described_anew && self.idle().await {
            self.running = None;
        }
        self.follow().await
    }

    async fn idle(&self) -> bool {
        match &self.running {
            Some(running) => !running.in_use().await.unwrap_or(true),
            None => true,
        }
    }

    pub(crate) async fn follow(&mut self) -> Result<(), String> {
        self.retry_at = None;
        if !self.pick.wanted() {
            self.running = None;
            return Ok(());
        }
        if self.running.is_none() {
            match Together::start(
                &self.config_file,
                &self.pick.description,
                self.pipewire_dir.as_deref(),
            )
            .await
            {
                Ok(running) => self.running = Some(running),
                Err(error) => {
                    self.retry_at = Some(Instant::now() + RESTART_AFTER);
                    return Err(error.to_string());
                }
            }
        }
        let Some(running) = self.running.as_mut() else {
            return Ok(());
        };
        running
            .set_members(&self.pick.sinks)
            .await
            .map_err(|error| error.to_string())
    }

    pub(crate) async fn rejoin(&mut self, sink: &str) {
        if let Some(running) = self.running.as_mut()
            && let Err(error) = running.rejoin(sink).await
        {
            log::warn!("{sink} didn't rejoin the together output: {error}");
        }
    }

    pub(crate) fn ended(&mut self) {
        self.running = None;
        if self.pick.wanted() {
            self.retry_at = Some(Instant::now() + RESTART_AFTER);
        }
    }
}
