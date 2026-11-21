use std::collections::HashMap;
use std::collections::VecDeque;
use std::time::Duration;
use std::time::Instant;

pub const PAIRING_WINDOW: Duration = Duration::from_mins(1);
pub const PASSKEY_WAIT: Duration = Duration::from_secs(10);
pub const CLAIM_WAIT: Duration = Duration::from_mins(2);
pub const AFTER_CONFIRMING: Duration = Duration::from_mins(1);
pub const WINDOWS_PER_DEVICE: usize = 3;
pub const WINDOW_RATE_SPAN: Duration = Duration::from_mins(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    Opened,
    AlreadyOpen,
    TooSoon,
    NotNeeded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    First,
    Again,
    Last,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Confirm { device: String, checked: bool },
    Wait,
    Refuse,
}

#[derive(Debug, Clone)]
struct Window {
    device: String,
    until: Instant,
    passkey: Option<u32>,
    asked: u32,
    confirmed: bool,
}

#[derive(Debug, Default)]
pub struct Pairings {
    window: Option<Window>,
    opened: HashMap<String, VecDeque<Instant>>,
    confirmed_at: Option<Instant>,
}

impl Pairings {
    pub fn expect(&mut self, device: &str, needed: bool, now: Instant) -> Opening {
        if !needed {
            return Opening::NotNeeded;
        }
        if self.open(now).is_some_and(|window| window.device == device) {
            return Opening::AlreadyOpen;
        }
        if self
            .confirmed_at
            .is_some_and(|at| now.duration_since(at) < AFTER_CONFIRMING)
        {
            return Opening::TooSoon;
        }
        let opened = self.opened.entry(device.to_owned()).or_default();
        opened.retain(|at| now.duration_since(*at) < WINDOW_RATE_SPAN);
        if opened.len() >= WINDOWS_PER_DEVICE {
            return Opening::TooSoon;
        }
        opened.push_back(now);
        self.window = Some(Window {
            device: device.to_owned(),
            until: now + PAIRING_WINDOW,
            passkey: None,
            asked: 0,
            confirmed: false,
        });
        Opening::Opened
    }

    pub fn passkey_told(&mut self, device: &str, passkey: u32, now: Instant) -> bool {
        match self.open(now) {
            Some(window) if window.device == device && !window.confirmed => {
                window.passkey = Some(passkey);
                true
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn is_open(&self, now: Instant) -> bool {
        self.window
            .as_ref()
            .is_some_and(|window| now < window.until)
    }

    pub fn close_if_over(&mut self, now: Instant) -> bool {
        let over = self.window.is_some() && !self.is_open(now);
        if over {
            self.window = None;
        }
        over
    }

    fn open(&mut self, now: Instant) -> Option<&mut Window> {
        self.window.as_mut().filter(|window| now < window.until)
    }

    pub fn decide(&mut self, passkey: u32, look: Look, now: Instant) -> Verdict {
        let Some(window) = self.open(now).filter(|window| !window.confirmed) else {
            return Verdict::Refuse;
        };
        if look == Look::First {
            window.asked += 1;
        }
        let verdict = match (window.passkey, look) {
            (Some(told), _) if told == passkey => Verdict::Confirm {
                device: window.device.clone(),
                checked: true,
            },
            (None, Look::First | Look::Again) => Verdict::Wait,
            (None, Look::Last) if window.asked == 1 => Verdict::Confirm {
                device: window.device.clone(),
                checked: false,
            },
            (Some(_), _) | (None, Look::Last) => Verdict::Refuse,
        };
        window.confirmed = matches!(verdict, Verdict::Confirm { .. });
        if window.confirmed {
            self.confirmed_at = Some(now);
        }
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSKEY: u32 = 123_456;

    #[test]
    fn nothing_is_confirmed_without_a_window() {
        let mut pairings = Pairings::default();
        assert_eq!(
            pairings.decide(PASSKEY, Look::First, Instant::now()),
            Verdict::Refuse
        );
    }

    #[test]
    fn the_passkey_the_device_told_over_the_link_is_confirmed_once() {
        let now = Instant::now();
        let mut pairings = Pairings::default();
        pairings.expect("tab", true, now);
        assert!(pairings.passkey_told("tab", PASSKEY, now));
        assert_eq!(
            pairings.decide(PASSKEY, Look::First, now),
            Verdict::Confirm {
                device: "tab".into(),
                checked: true
            }
        );
        assert!(pairings.is_open(now));
        assert_eq!(pairings.decide(PASSKEY, Look::First, now), Verdict::Refuse);
    }

    #[test]
    fn a_different_passkey_is_refused() {
        let now = Instant::now();
        let mut pairings = Pairings::default();
        pairings.expect("tab", true, now);
        pairings.passkey_told("tab", PASSKEY, now);
        assert_eq!(pairings.decide(654_321, Look::First, now), Verdict::Refuse);
        assert!(pairings.is_open(now));
    }

    #[test]
    fn only_the_device_that_asked_can_tell_the_passkey() {
        let now = Instant::now();
        let mut pairings = Pairings::default();
        pairings.expect("tab", true, now);
        assert!(!pairings.passkey_told("phone", PASSKEY, now));
        assert_eq!(pairings.decide(PASSKEY, Look::First, now), Verdict::Wait);
        assert_eq!(pairings.decide(PASSKEY, Look::Again, now), Verdict::Wait);
        assert!(pairings.passkey_told("tab", PASSKEY, now));
        assert!(matches!(
            pairings.decide(PASSKEY, Look::Again, now),
            Verdict::Confirm { checked: true, .. }
        ));
    }

    #[test]
    fn the_first_request_is_confirmed_unchecked_when_no_passkey_comes() {
        let now = Instant::now();
        let mut pairings = Pairings::default();
        pairings.expect("tab", true, now);
        assert_eq!(pairings.decide(PASSKEY, Look::First, now), Verdict::Wait);
        assert_eq!(
            pairings.decide(PASSKEY, Look::Last, now + PASSKEY_WAIT),
            Verdict::Confirm {
                device: "tab".into(),
                checked: false
            }
        );
    }

    #[test]
    fn a_second_request_in_the_window_needs_the_passkey() {
        let now = Instant::now();
        let mut pairings = Pairings::default();
        pairings.expect("tab", true, now);
        assert_eq!(pairings.decide(PASSKEY, Look::First, now), Verdict::Wait);
        assert_eq!(pairings.decide(111_111, Look::First, now), Verdict::Wait);
        assert_eq!(
            pairings.decide(PASSKEY, Look::Last, now + PASSKEY_WAIT),
            Verdict::Refuse
        );
    }

    #[test]
    fn asking_again_never_keeps_the_window_open_or_resets_it() {
        let now = Instant::now();
        let mut pairings = Pairings::default();
        assert_eq!(pairings.expect("tab", true, now), Opening::Opened);
        pairings.passkey_told("tab", PASSKEY, now);
        let later = now + PAIRING_WINDOW / 2;
        assert_eq!(pairings.expect("tab", true, later), Opening::AlreadyOpen);
        assert!(!pairings.is_open(now + PAIRING_WINDOW));
        assert!(matches!(
            pairings.decide(PASSKEY, Look::First, later),
            Verdict::Confirm { checked: true, .. }
        ));
        assert_eq!(
            pairings.expect("tab", true, later + PAIRING_WINDOW / 4),
            Opening::AlreadyOpen
        );
        assert_eq!(
            pairings.expect("phone", true, later + PAIRING_WINDOW / 4),
            Opening::TooSoon
        );
        assert_eq!(
            pairings.decide(PASSKEY, Look::First, later + PAIRING_WINDOW / 4),
            Verdict::Refuse
        );
        assert_eq!(
            pairings.expect("phone", true, later + AFTER_CONFIRMING),
            Opening::Opened
        );
    }

    #[test]
    fn a_device_gets_only_a_few_windows_in_a_while() {
        let start = Instant::now();
        let mut pairings = Pairings::default();
        let mut now = start;
        for _ in 0..WINDOWS_PER_DEVICE {
            assert_eq!(pairings.expect("tab", true, now), Opening::Opened);
            now += PAIRING_WINDOW;
        }
        assert_eq!(pairings.expect("tab", true, now), Opening::TooSoon);
        assert!(!pairings.is_open(now));
        assert_eq!(pairings.expect("phone", true, now), Opening::Opened);
        assert_eq!(
            pairings.expect("tab", true, start + WINDOW_RATE_SPAN),
            Opening::Opened
        );
    }

    #[test]
    fn a_device_already_bonded_and_claimed_opens_no_window() {
        let now = Instant::now();
        let mut pairings = Pairings::default();
        assert_eq!(pairings.expect("tab", false, now), Opening::NotNeeded);
        assert!(!pairings.is_open(now));
    }

    #[test]
    fn the_window_closes_after_a_minute() {
        let now = Instant::now();
        let mut pairings = Pairings::default();
        pairings.expect("tab", true, now);
        let later = now + PAIRING_WINDOW;
        assert!(!pairings.is_open(later));
        assert!(pairings.close_if_over(later));
        assert!(!pairings.close_if_over(later));
        assert_eq!(
            pairings.decide(PASSKEY, Look::First, later),
            Verdict::Refuse
        );
    }
}
