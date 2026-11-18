use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;

use super::cuts::Cuts;
use super::player::Player;
use super::quiet::Quiet;
use super::sample::DecodeError;
use super::sample::Sample;
use super::sample::decoded_cuts;
use super::sound_presses::Sounds;

#[derive(Debug, Deserialize)]
pub(super) struct Choice {
    #[serde(default)]
    key: Option<Cuts<PathBuf>>,
    #[serde(default)]
    click: Option<Cuts<PathBuf>>,
    volume: f64,
}

impl Choice {
    #[must_use]
    pub(super) fn lacks_a_press(&self) -> bool {
        [&self.key, &self.click]
            .into_iter()
            .flatten()
            .any(|cuts| cuts.press.is_empty())
    }
}

#[derive(Default)]
pub(super) struct Chosen {
    key: Option<Cuts<Sample>>,
    click: Option<Cuts<Sample>>,
    volume: f64,
    quiet: Quiet,
    player: Option<Player>,
}

async fn reuse_or_decode(
    current: [Option<&Cuts<Sample>>; 2],
    wanted: Option<&Cuts<PathBuf>>,
) -> Result<Option<Cuts<Sample>>, DecodeError> {
    let Some(wanted) = wanted else {
        return Ok(None);
    };
    let decoded_before: Vec<&Sample> = current
        .into_iter()
        .flatten()
        .flat_map(|cuts| cuts.entries().into_iter().map(|(_, sample)| sample))
        .collect();
    decoded_cuts(wanted, &decoded_before).await.map(Some)
}

impl Chosen {
    pub(super) async fn choose(&mut self, choice: Choice) -> Result<(), DecodeError> {
        let volume = choice.volume.clamp(0.0, 1.0);
        let current = [self.key.as_ref(), self.click.as_ref()];
        let (key, click) = if volume > 0.0 {
            (
                reuse_or_decode(current, choice.key.as_ref()).await?,
                reuse_or_decode(current, choice.click.as_ref()).await?,
            )
        } else {
            (None, None)
        };
        self.key = key;
        self.click = click;
        self.volume = volume;
        self.apply().await;
        Ok(())
    }

    pub(super) async fn set_quiet(&mut self, quiet: Quiet) {
        if self.quiet != quiet {
            self.quiet = quiet;
            self.apply().await;
        }
    }

    fn sounds(&self) -> Option<Sounds> {
        if self.quiet.is_quiet() || (self.key.is_none() && self.click.is_none()) {
            return None;
        }
        let playable = |cuts: &Cuts<Sample>| cuts.map(|sample| Arc::clone(&sample.pcm));
        Some(Sounds {
            key: self.key.as_ref().map(playable),
            click: self.click.as_ref().map(playable),
            volume: self.volume,
        })
    }

    async fn apply(&mut self) {
        match (self.player.take(), self.sounds()) {
            (Some(player), Some(sounds)) => {
                player.update_if_running(sounds);
                self.player = Some(player);
            }
            (Some(player), None) => player.stop().await,
            (None, Some(sounds)) => match Player::start(sounds) {
                Ok(player) => self.player = Some(player),
                Err(error) => log::warn!("clicks: starting the sound thread: {error}"),
            },
            (None, None) => {}
        }
    }
}
