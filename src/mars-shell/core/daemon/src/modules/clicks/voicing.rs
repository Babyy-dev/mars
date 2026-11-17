use std::sync::Arc;

use super::cuts::Cuts;
use super::presses::Input;
use super::presses::Motion;
use super::presses::Press;

pub(super) type Pcm = Arc<[i16]>;

pub(super) const KEY_BACKSPACE: u32 = 14;
pub(super) const KEY_ENTER: u32 = 28;
pub(super) const KEY_SPACE: u32 = 57;
const KEY_KEYPAD_ENTER: u32 = 96;
const FIRST_KEY_WITH_ITS_OWN_FEEDBACK: u32 = 113;
const BOARD_KEYS_PAST_IT: [u32; 3] = [125, 126, 127];
pub(super) const BUTTON_LEFT: u32 = 272;
pub(super) const BUTTON_RIGHT: u32 = 273;
const RELEASE_GAIN: f64 = 0.6;
const PRESS_GAIN: f64 = 1.0;
const SPREADING_FACTOR: u64 = 0x9e37_79b9_7f4a_7c15;
const SPREAD_BITS: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Strike<'cuts> {
    pub pcm: &'cuts Pcm,
    pub gain: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HeldButton {
    button: u32,
    press_index: usize,
}

#[derive(Debug, Default)]
pub(super) struct Voicing {
    held_buttons: Vec<HeldButton>,
}

#[must_use]
fn has_its_own_feedback(key: u32) -> bool {
    key >= FIRST_KEY_WITH_ITS_OWN_FEEDBACK && !BOARD_KEYS_PAST_IT.contains(&key)
}

#[must_use]
fn spread_into(code: u32, pool: usize) -> usize {
    let spread = u64::from(code).wrapping_mul(SPREADING_FACTOR) >> SPREAD_BITS;
    let pool = u64::try_from(pool).expect("a pool of cuts is small");
    usize::try_from(spread % pool).expect("an index below the pool's length fits in usize")
}

fn key_press_cut(cuts: &Cuts<Pcm>, key: u32) -> &Pcm {
    let own = match key {
        KEY_SPACE => cuts.space.as_ref(),
        KEY_ENTER | KEY_KEYPAD_ENTER => cuts.enter.as_ref(),
        KEY_BACKSPACE => cuts.backspace.as_ref(),
        _ => None,
    };
    own.unwrap_or_else(|| &cuts.press[spread_into(key, cuts.press.len())])
}

fn release_cut(cuts: &Cuts<Pcm>, press_index: usize, code: u32) -> Option<&Pcm> {
    if cuts.release.is_empty() {
        return None;
    }
    cuts.release
        .get(press_index)
        .or_else(|| cuts.release.get(spread_into(code, cuts.release.len())))
}

impl Voicing {
    pub(super) fn strike<'cuts>(
        &mut self,
        cuts: &'cuts Cuts<Pcm>,
        press: Press,
    ) -> Option<Strike<'cuts>> {
        match press.input {
            Input::Key(key) if has_its_own_feedback(key) => None,
            Input::Key(key) => key_strike(cuts, key, press.motion),
            Input::Button(button) => self.button_strike(cuts, button, press.motion),
        }
    }

    fn button_strike<'cuts>(
        &mut self,
        cuts: &'cuts Cuts<Pcm>,
        button: u32,
        motion: Motion,
    ) -> Option<Strike<'cuts>> {
        match motion {
            Motion::Down => {
                let press_index = fastrand::usize(..cuts.press.len());
                self.held_buttons.retain(|held| held.button != button);
                self.held_buttons.push(HeldButton {
                    button,
                    press_index,
                });
                let pressed = match button {
                    BUTTON_RIGHT => cuts.right.as_ref(),
                    _ => None,
                };
                let pcm = pressed.unwrap_or(&cuts.press[press_index]);
                Some(Strike {
                    pcm,
                    gain: PRESS_GAIN,
                })
            }
            Motion::Up => {
                let held = self
                    .held_buttons
                    .iter()
                    .position(|held| held.button == button)?;
                let held = self.held_buttons.swap_remove(held);
                Some(Strike {
                    pcm: release_cut(cuts, held.press_index, button)?,
                    gain: RELEASE_GAIN,
                })
            }
        }
    }
}

fn key_strike(cuts: &Cuts<Pcm>, key: u32, motion: Motion) -> Option<Strike<'_>> {
    match motion {
        Motion::Down => Some(Strike {
            pcm: key_press_cut(cuts, key),
            gain: PRESS_GAIN,
        }),
        Motion::Up => Some(Strike {
            pcm: release_cut(cuts, spread_into(key, cuts.press.len()), key)?,
            gain: RELEASE_GAIN,
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::ops::Range;

    use super::*;

    const KEY_A: u32 = 30;
    const KEY_VOLUME_UP: u32 = 115;
    const KEY_BRIGHTNESS_UP: u32 = 225;
    const KEY_LEFT_SUPER: u32 = 125;

    fn cut(level: i16) -> Pcm {
        vec![level; 4].into()
    }

    fn pool(levels: Range<i16>) -> Vec<Pcm> {
        levels.map(cut).collect()
    }

    fn board() -> Cuts<Pcm> {
        Cuts {
            press: pool(0..8),
            release: pool(100..104),
            space: Some(cut(57)),
            enter: Some(cut(28)),
            backspace: None,
            right: Some(cut(273)),
        }
    }

    fn key(code: u32, motion: Motion) -> Press {
        Press {
            input: Input::Key(code),
            motion,
        }
    }

    fn button(code: u32, motion: Motion) -> Press {
        Press {
            input: Input::Button(code),
            motion,
        }
    }

    fn level(strike: Option<Strike<'_>>) -> Option<i16> {
        strike.map(|strike| strike.pcm[0])
    }

    #[test]
    fn a_key_keeps_its_voice_and_keys_spread_over_the_pool() {
        let cuts = board();
        let mut voicing = Voicing::default();
        let first = level(voicing.strike(&cuts, key(KEY_A, Motion::Down)));
        for _ in 0..10 {
            assert_eq!(
                level(voicing.strike(&cuts, key(KEY_A, Motion::Down))),
                first
            );
        }
        let letters = 16..=50;
        let voices: BTreeSet<Option<i16>> = letters
            .map(|code| level(voicing.strike(&cuts, key(code, Motion::Down))))
            .collect();
        assert!(voices.len() >= 6, "{voices:?}");
    }

    #[test]
    fn space_enter_and_backspace_use_their_own_cut_when_there_is_one() {
        let cuts = board();
        let mut voicing = Voicing::default();
        let down =
            |voicing: &mut Voicing, code| level(voicing.strike(&cuts, key(code, Motion::Down)));
        assert_eq!(down(&mut voicing, KEY_SPACE), Some(57));
        assert_eq!(down(&mut voicing, KEY_ENTER), Some(28));
        assert_eq!(down(&mut voicing, KEY_KEYPAD_ENTER), Some(28));
        let backspace = down(&mut voicing, KEY_BACKSPACE).unwrap();
        assert!((0..8).contains(&backspace), "no own cut: from the pool");
    }

    #[test]
    fn a_release_matches_its_press_and_is_quieter() {
        let cuts = board();
        let mut voicing = Voicing::default();
        for code in 16..=50 {
            let pressed = level(voicing.strike(&cuts, key(code, Motion::Down))).unwrap();
            let released = voicing.strike(&cuts, key(code, Motion::Up)).unwrap();
            let released_level = released.pcm[0];
            if pressed < 4 {
                assert_eq!(released_level, 100 + pressed, "the same index");
            } else {
                assert!((100..104).contains(&released_level), "a shorter pool");
            }
            assert!(released.gain < PRESS_GAIN);
        }
    }

    #[test]
    fn no_release_cuts_means_a_silent_release() {
        let mut cuts = board();
        cuts.release.clear();
        let mut voicing = Voicing::default();
        assert_eq!(voicing.strike(&cuts, key(KEY_A, Motion::Up)), None);
        voicing.strike(&cuts, button(BUTTON_LEFT, Motion::Down));
        assert_eq!(voicing.strike(&cuts, button(BUTTON_LEFT, Motion::Up)), None);
    }

    #[test]
    fn a_key_with_its_own_feedback_makes_no_click() {
        let cuts = board();
        let mut voicing = Voicing::default();
        for code in [KEY_VOLUME_UP, KEY_BRIGHTNESS_UP] {
            assert_eq!(voicing.strike(&cuts, key(code, Motion::Down)), None);
            assert_eq!(voicing.strike(&cuts, key(code, Motion::Up)), None);
        }
        assert!(
            voicing
                .strike(&cuts, key(KEY_LEFT_SUPER, Motion::Down))
                .is_some()
        );
    }

    #[test]
    fn buttons_press_release_and_right_click() {
        let cuts = board();
        let mut voicing = Voicing::default();
        let left = level(voicing.strike(&cuts, button(BUTTON_LEFT, Motion::Down))).unwrap();
        assert!((0..8).contains(&left));
        let released = level(voicing.strike(&cuts, button(BUTTON_LEFT, Motion::Up))).unwrap();
        assert!((100..104).contains(&released));
        if left < 4 {
            assert_eq!(released, 100 + left);
        }
        assert_eq!(
            voicing.strike(&cuts, button(BUTTON_LEFT, Motion::Up)),
            None,
            "a release without its press"
        );
        assert_eq!(
            level(voicing.strike(&cuts, button(BUTTON_RIGHT, Motion::Down))),
            Some(273)
        );
        let mut plain = board();
        plain.right = None;
        let right = level(voicing.strike(&plain, button(BUTTON_RIGHT, Motion::Down))).unwrap();
        assert!((0..8).contains(&right));
    }
}
