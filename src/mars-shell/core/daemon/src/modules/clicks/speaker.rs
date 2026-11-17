use std::time::Duration;
use std::time::Instant;

use super::sound_card::Output;
use super::sound_card::OutputError;
use super::sound_card::SoundCard;

const CLOSE_AFTER: Duration = Duration::from_mins(1);

pub(super) struct Speaker<'card> {
    card: &'card SoundCard,
    output: Option<Output<'card>>,
    resting_since: Instant,
    warned: bool,
}

impl<'card> Speaker<'card> {
    pub(super) fn new(card: &'card SoundCard) -> Speaker<'card> {
        Speaker {
            card,
            output: None,
            resting_since: Instant::now(),
            warned: false,
        }
    }

    #[must_use]
    pub(super) fn closes_in(&self) -> Option<Duration> {
        self.output.as_ref()?;
        Some(CLOSE_AFTER.saturating_sub(self.resting_since.elapsed()))
    }

    pub(super) fn close_if_rested(&mut self) {
        if self.resting_since.elapsed() >= CLOSE_AFTER {
            self.output = None;
        }
    }

    pub(super) fn ready(&mut self) -> Option<&Output<'card>> {
        if let Some(output) = &self.output
            && output.prepare().is_err()
        {
            self.output = None;
        }
        if self.output.is_none() {
            match self.card.open() {
                Ok(output) => self.output = Some(output),
                Err(error) => self.warn_once(&error),
            }
        }
        self.output.as_ref()
    }

    pub(super) fn rest(&mut self) {
        if let Some(output) = &self.output {
            output.stop();
        }
        self.resting_since = Instant::now();
    }

    pub(super) fn close_after(&mut self, error: &OutputError) {
        self.warn_once(error);
        self.output = None;
        self.resting_since = Instant::now();
    }

    fn warn_once(&mut self, error: &OutputError) {
        if !self.warned {
            log::warn!("clicks: {error}");
            self.warned = true;
        }
    }
}
