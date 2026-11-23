use serde_json::Value;
use tokio::time::Instant;

use super::pending_launch::{Fate, PendingLaunch};
use super::skeleton::Effect;

#[derive(Default)]
pub(super) struct Board {
    launches: Vec<PendingLaunch>,
}

impl Board {
    pub(super) fn add(&mut self, launch: PendingLaunch) {
        self.launches.push(launch);
    }

    #[must_use]
    pub(super) fn window_opened(&mut self, class: &str) -> Vec<Effect> {
        let class = class.to_lowercase();
        let mut effects = Vec::new();
        self.launches.retain(|launch| {
            let done = launch.has_window_among(std::slice::from_ref(&class));
            if done {
                effects.extend(release_of(launch));
            }
            !done
        });
        effects
    }

    pub(super) fn claimed(&mut self, token: &str) {
        self.launches.retain(|launch| launch.token != token);
    }

    pub(super) fn cancelled(&mut self, token: &str) -> Option<PendingLaunch> {
        let at = self
            .launches
            .iter()
            .position(|launch| launch.token == token)?;
        Some(self.launches.remove(at))
    }

    pub(super) fn slot_released(&mut self, token: &str) {
        if let Some(launch) = self
            .launches
            .iter_mut()
            .find(|launch| launch.token == token)
        {
            launch.reserved = false;
        }
    }

    #[must_use]
    pub(super) fn process_exited(
        &mut self,
        token: &str,
        now: Instant,
        open_classes: &[String],
    ) -> Vec<Effect> {
        let Some(at) = self
            .launches
            .iter()
            .position(|launch| launch.token == token)
        else {
            return Vec::new();
        };
        if self.launches[at].has_window_among(open_classes) {
            return release_of(&self.launches.remove(at)).into_iter().collect();
        }
        self.launches[at].process_exited(now);
        Vec::new()
    }

    #[must_use]
    pub(super) fn advance(&mut self, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.launches.retain_mut(|launch| {
            let before = launch.phase;
            let fate = launch.advance(now);
            if launch.reserved && launch.phase != before {
                effects.extend(launch.caption().map(|text| Effect::Caption {
                    token: launch.token.clone(),
                    text,
                }));
            }
            if fate == Fate::Remove {
                effects.extend(release_of(launch));
            }
            fate == Fate::Keep
        });
        effects
    }

    #[must_use]
    pub(super) fn next_deadline(&self) -> Option<Instant> {
        self.launches.iter().map(PendingLaunch::next_deadline).min()
    }

    #[must_use]
    pub(super) fn rows(&self) -> Vec<Value> {
        self.launches.iter().map(PendingLaunch::row).collect()
    }
}

pub(super) fn release_of(launch: &PendingLaunch) -> Option<Effect> {
    launch.reserved.then(|| Effect::Release {
        token: launch.token.clone(),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::pending_launch::{
        EXIT_GRACE, GAVE_UP_HOLD, GIVE_UP_AFTER, STARTING_TEXT_AFTER, sample,
    };
    use super::*;

    fn board_with(tokens_and_classes: &[(&str, &str)]) -> (Board, Instant) {
        let start = Instant::now();
        let mut board = Board::default();
        for (token, class) in tokens_and_classes {
            let (started, identity) = sample(token, false, &[class]);
            board.add(PendingLaunch::new(started, 0, identity, start));
        }
        (board, start)
    }

    fn tokens(board: &Board) -> Vec<String> {
        board
            .rows()
            .iter()
            .map(|row| row["id"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn an_idle_board_has_no_rows_and_no_deadline() {
        let board = Board::default();
        assert!(board.rows().is_empty());
        assert_eq!(board.next_deadline(), None);
    }

    #[test]
    fn the_deadline_is_the_soonest_of_all_launches() {
        let (mut board, start) = board_with(&[("a", "one")]);
        let later = start + Duration::from_secs(1);
        let (started, identity) = sample("b", false, &["two"]);
        board.add(PendingLaunch::new(started, 0, identity, later));
        assert_eq!(board.next_deadline(), Some(start + STARTING_TEXT_AFTER));
        drop(board.advance(start + STARTING_TEXT_AFTER));
        assert_eq!(board.next_deadline(), Some(later + STARTING_TEXT_AFTER));
    }

    #[test]
    fn a_matching_window_ends_only_its_own_launch() {
        let (mut board, _) = board_with(&[("a", "one"), ("b", "two")]);
        drop(board.window_opened("One"));
        assert_eq!(tokens(&board), ["b"]);
        drop(board.window_opened("unrelated"));
        assert_eq!(tokens(&board), ["b"]);
    }

    #[test]
    fn a_claim_ends_the_launch_with_that_token() {
        let (mut board, _) = board_with(&[("a", "one"), ("b", "two")]);
        board.claimed("b");
        assert_eq!(tokens(&board), ["a"]);
        board.claimed("nobody");
        assert_eq!(tokens(&board), ["a"]);
    }

    #[test]
    fn a_cancel_hands_back_only_the_launch_with_that_token() {
        let (mut board, _) = board_with(&[("a", "one"), ("b", "two")]);
        let cancelled = board.cancelled("a").unwrap();
        assert_eq!(cancelled.token, "a");
        assert_eq!(
            cancelled.unit.as_deref(),
            Some("app-Hyprland-sample-a.scope")
        );
        assert_eq!(tokens(&board), ["b"]);
        assert!(board.cancelled("a").is_none());
    }

    #[test]
    fn an_exit_with_a_window_already_open_ends_at_once() {
        let (mut board, start) = board_with(&[("a", "one")]);
        drop(board.process_exited("a", start, &["one".to_string()]));
        assert!(board.rows().is_empty());
    }

    #[test]
    fn an_exit_without_a_window_gives_up_after_the_grace_and_goes_after_the_hold() {
        let (mut board, start) = board_with(&[("a", "one")]);
        drop(board.process_exited("a", start, &["other".to_string()]));
        assert_eq!(board.rows()[0]["phase"], "waiting");
        drop(board.advance(start + EXIT_GRACE));
        assert_eq!(board.rows()[0]["phase"], "gave_up");
        drop(board.advance(start + EXIT_GRACE + GAVE_UP_HOLD));
        assert!(board.rows().is_empty());
    }

    #[test]
    fn a_window_within_the_grace_ends_the_launch_before_it_gives_up() {
        let (mut board, start) = board_with(&[("a", "one")]);
        drop(board.process_exited("a", start, &[]));
        drop(board.window_opened("one"));
        assert!(board.rows().is_empty());
    }

    #[test]
    fn a_launch_that_never_shows_a_window_gives_up_at_twelve_seconds() {
        let (mut board, start) = board_with(&[("a", "one")]);
        drop(board.advance(start + STARTING_TEXT_AFTER));
        assert_eq!(board.rows()[0]["phase"], "starting");
        drop(board.advance(start + GIVE_UP_AFTER));
        assert_eq!(board.rows()[0]["phase"], "gave_up");
        drop(board.advance(start + GIVE_UP_AFTER + GAVE_UP_HOLD));
        assert!(board.rows().is_empty());
        assert_eq!(board.next_deadline(), None);
    }
}
