use std::time::Duration;

use tokio::time::Instant;

use super::layout::Layout;

const SECONDS_TO_DECIDE: u64 = 10;
const TICK: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
pub(super) struct Trial {
    pub tried: Layout,
    pub seconds_left: u64,
    pub next_tick: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tick {
    StillWaiting,
    TimeIsUp,
    StillGoingBack,
}

impl Trial {
    #[must_use]
    pub(super) fn started(tried: Layout) -> Trial {
        Trial {
            tried,
            seconds_left: SECONDS_TO_DECIDE,
            next_tick: Instant::now() + TICK,
        }
    }

    pub(super) fn ticked(&mut self) -> Tick {
        self.next_tick += TICK;
        match self.seconds_left {
            0 => Tick::StillGoingBack,
            1 => {
                self.seconds_left = 0;
                Tick::TimeIsUp
            }
            more => {
                self.seconds_left = more - 1;
                Tick::StillWaiting
            }
        }
    }
}
