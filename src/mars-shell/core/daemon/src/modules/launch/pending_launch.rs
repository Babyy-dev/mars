use std::time::Duration;

use serde_json::{Value, json};
use tokio::time::Instant;

use super::app_identity::AppIdentity;
use super::commands::Started;

pub(super) const STARTING_TEXT_AFTER: Duration = Duration::from_secs(3);
pub(super) const GIVE_UP_AFTER: Duration = Duration::from_secs(12);
pub(super) const GAVE_UP_HOLD: Duration = Duration::from_millis(1600);
pub(super) const EXIT_GRACE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Waiting,
    Starting,
    GaveUp,
}

impl Phase {
    fn word(self) -> &'static str {
        match self {
            Phase::Waiting => "waiting",
            Phase::Starting => "starting",
            Phase::GaveUp => "gave_up",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fate {
    Keep,
    Remove,
}

#[derive(Debug)]
pub(super) struct PendingLaunch {
    pub token: String,
    desktop_id: String,
    pid: u32,
    pub unit: Option<String>,
    started_at_ms: i64,
    pub identity: AppIdentity,
    started: Instant,
    pub phase: Phase,
    pub reserved: bool,
    gave_up_at: Option<Instant>,
    exit_grace_ends: Option<Instant>,
}

impl PendingLaunch {
    pub(super) fn new(
        started: Started,
        started_at_ms: i64,
        identity: AppIdentity,
        now: Instant,
    ) -> PendingLaunch {
        PendingLaunch {
            token: started.token,
            desktop_id: started.desktop_id,
            pid: started.pid,
            unit: started.unit,
            started_at_ms,
            identity,
            started: now,
            phase: Phase::Waiting,
            reserved: false,
            gave_up_at: None,
            exit_grace_ends: None,
        }
    }

    pub(super) fn caption(&self) -> Option<String> {
        let name = &self.identity.name;
        match self.phase {
            Phase::Waiting => None,
            Phase::Starting => Some(format!("{name} is starting")),
            Phase::GaveUp => Some(format!("{name} didn't open a window")),
        }
    }

    pub(super) fn has_window_among(&self, open_classes: &[String]) -> bool {
        open_classes
            .iter()
            .any(|class| self.identity.classes.contains(class))
    }

    pub(super) fn process_exited(&mut self, now: Instant) {
        if self.phase != Phase::GaveUp {
            self.exit_grace_ends = Some(now + EXIT_GRACE);
        }
    }

    pub(super) fn next_deadline(&self) -> Instant {
        if let Some(gave_up_at) = self.gave_up_at {
            return gave_up_at + GAVE_UP_HOLD;
        }
        let mut deadline = self.started + GIVE_UP_AFTER;
        if self.phase == Phase::Waiting && !self.identity.mars {
            deadline = self.started + STARTING_TEXT_AFTER;
        }
        match self.exit_grace_ends {
            Some(grace_ends) => deadline.min(grace_ends),
            None => deadline,
        }
    }

    pub(super) fn advance(&mut self, now: Instant) -> Fate {
        if let Some(gave_up_at) = self.gave_up_at {
            return if now >= gave_up_at + GAVE_UP_HOLD {
                Fate::Remove
            } else {
                Fate::Keep
            };
        }
        let grace_over = self.exit_grace_ends.is_some_and(|ends| now >= ends);
        if now >= self.started + GIVE_UP_AFTER || grace_over {
            self.phase = Phase::GaveUp;
            self.gave_up_at = Some(now);
        } else if self.phase == Phase::Waiting
            && !self.identity.mars
            && now >= self.started + STARTING_TEXT_AFTER
        {
            self.phase = Phase::Starting;
        }
        Fate::Keep
    }

    pub(super) fn row(&self) -> Value {
        json!({
            "id": self.token,
            "desktop_id": self.desktop_id,
            "name": self.identity.name,
            "started_at_ms": self.started_at_ms,
            "pid": self.pid,
            "mars": self.identity.mars,
            "class_hint": self.identity.class_hint,
            "icon_path": self.identity.icon_path,
            "phase": self.phase.word(),
        })
    }
}

#[cfg(test)]
pub(super) fn sample(token: &str, mars: bool, classes: &[&str]) -> (Started, AppIdentity) {
    let started = Started {
        token: token.into(),
        desktop_id: "sample.desktop".into(),
        pid: 1,
        unit: Some(format!("app-Hyprland-sample-{token}.scope")),
    };
    let identity = AppIdentity {
        name: "Sample".into(),
        mars,
        class_hint: classes[0].into(),
        classes: classes.iter().map(ToString::to_string).collect(),
        icon_path: None,
    };
    (started, identity)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(mars: bool) -> (PendingLaunch, Instant) {
        let start = Instant::now();
        let (started, identity) = sample("t", mars, &["sample"]);
        (PendingLaunch::new(started, 0, identity, start), start)
    }

    #[test]
    fn an_app_waits_then_shows_text_then_gives_up_then_goes() {
        let (mut pending, start) = launch(false);
        assert_eq!(pending.phase, Phase::Waiting);
        assert_eq!(pending.next_deadline(), start + STARTING_TEXT_AFTER);
        pending.advance(start + STARTING_TEXT_AFTER - Duration::from_millis(1));
        assert_eq!(pending.phase, Phase::Waiting);
        pending.advance(start + STARTING_TEXT_AFTER);
        assert_eq!(pending.phase, Phase::Starting);
        assert_eq!(pending.next_deadline(), start + GIVE_UP_AFTER);
        pending.advance(start + GIVE_UP_AFTER);
        assert_eq!(pending.phase, Phase::GaveUp);
        let gave_up = start + GIVE_UP_AFTER;
        assert_eq!(pending.next_deadline(), gave_up + GAVE_UP_HOLD);
        assert_eq!(pending.advance(gave_up + GAVE_UP_HOLD / 2), Fate::Keep);
        assert_eq!(pending.advance(gave_up + GAVE_UP_HOLD), Fate::Remove);
    }

    #[test]
    fn a_mars_window_never_reaches_the_starting_phase() {
        let (mut pending, start) = launch(true);
        assert_eq!(pending.next_deadline(), start + GIVE_UP_AFTER);
        pending.advance(start + STARTING_TEXT_AFTER);
        assert_eq!(pending.phase, Phase::Waiting);
        pending.advance(start + GIVE_UP_AFTER);
        assert_eq!(pending.phase, Phase::GaveUp);
    }

    #[test]
    fn a_late_tick_goes_straight_to_gave_up() {
        let (mut pending, start) = launch(false);
        pending.advance(start + GIVE_UP_AFTER + Duration::from_secs(1));
        assert_eq!(pending.phase, Phase::GaveUp);
    }

    #[test]
    fn an_exit_gives_up_after_the_grace_unless_a_window_comes() {
        let (mut pending, start) = launch(false);
        let exit = start + Duration::from_millis(500);
        pending.process_exited(exit);
        assert_eq!(pending.next_deadline(), exit + EXIT_GRACE);
        pending.advance(exit + EXIT_GRACE - Duration::from_millis(1));
        assert_ne!(pending.phase, Phase::GaveUp);
        pending.advance(exit + EXIT_GRACE);
        assert_eq!(pending.phase, Phase::GaveUp);
    }

    #[test]
    fn an_exit_after_giving_up_changes_nothing() {
        let (mut pending, start) = launch(false);
        pending.advance(start + GIVE_UP_AFTER);
        let deadline = pending.next_deadline();
        pending.process_exited(start + GIVE_UP_AFTER);
        assert_eq!(pending.next_deadline(), deadline);
    }

    #[test]
    fn a_row_names_the_phase() {
        let (mut pending, start) = launch(false);
        assert_eq!(pending.row()["phase"], "waiting");
        pending.advance(start + STARTING_TEXT_AFTER);
        assert_eq!(pending.row()["phase"], "starting");
        assert_eq!(pending.row()["id"], "t");
    }
}
