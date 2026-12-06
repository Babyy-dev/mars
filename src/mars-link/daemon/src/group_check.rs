use std::future;
use std::time::SystemTime;

use crate::group_state::GroupState;
use crate::group_unit::GroupRun;
use crate::group_unit::GroupUnit;
use crate::hold_release::HoldRelease;
use crate::hold_release::ReleaseBaseline;
use crate::root_state::GaveUpWith;

struct GaveUp {
    reason: String,
    baseline: ReleaseBaseline,
}

#[derive(Default)]
pub(crate) struct GroupCheck {
    unjudged_start: Option<SystemTime>,
    gave_up: Option<GaveUp>,
    hold: Option<HoldRelease>,
}

impl GroupCheck {
    pub(crate) fn forget_gave_up(&mut self) {
        if self.gave_up.take().is_some() {
            log::info!("the direct Wi-Fi group may start again");
        }
        self.unjudged_start = None;
        self.hold = None;
    }

    pub(crate) async fn run(&mut self, unit: &GroupUnit, state: &GroupState, wanted: bool) -> bool {
        if wanted && self.gave_up.is_some() {
            return self.held_back(unit, state).await;
        }
        self.hold = None;
        match unit.set(wanted, self.unjudged_start).await {
            Ok(GroupRun::Started { at }) => {
                self.unjudged_start = Some(at);
                state.follow_run_started_at(at);
                true
            }
            Ok(GroupRun::Up) => {
                state.follow_run_already_up();
                true
            }
            Ok(GroupRun::GaveUp { with, run_started }) => {
                self.latch(state, with, run_started);
                self.hold(state);
                false
            }
            Ok(GroupRun::Down) => {
                state.stop_following();
                false
            }
            Err(error) => {
                log::warn!("the direct Wi-Fi group: {error}");
                state.stop_following();
                false
            }
        }
    }

    pub(crate) async fn hold_lifted(&mut self) {
        match &mut self.hold {
            Some(release) => release.released().await,
            None => future::pending().await,
        }
    }

    async fn held_back(&mut self, unit: &GroupUnit, state: &GroupState) -> bool {
        if unit.is_up().await {
            self.forget_gave_up();
            state.follow_run_already_up();
            return true;
        }
        self.hold(state);
        false
    }

    fn latch(&mut self, state: &GroupState, with: GaveUpWith, run_started: SystemTime) {
        self.unjudged_start = None;
        let own_reason = state.reason_since(run_started);
        let refused_without_a_reason = with == GaveUpWith::Refused && own_reason.is_none();
        let reason = own_reason.unwrap_or_else(|| with.unexplained().to_owned());
        log::info!(
            "the direct Wi-Fi group gave up ({reason}), so it waits to be asked again, for a \
             Wi-Fi interface or for ap0 to be freed"
        );
        self.gave_up = Some(GaveUp {
            reason,
            baseline: ReleaseBaseline::at_give_up(state.user(), refused_without_a_reason),
        });
    }

    fn hold(&mut self, state: &GroupState) {
        let Some(gave_up) = &self.gave_up else {
            return;
        };
        state.show_gave_up(&gave_up.reason);
        self.hold = Some(HoldRelease::opened(self.hold.take(), &gave_up.baseline));
    }
}
