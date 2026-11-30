use serde_json::{Value, json};

pub(super) const TOPIC: &str = "hypr.pinch";
const EVENT: &[u8] = b"marspinch>>";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PinchKind {
    #[default]
    Pinch,
    Spread,
}

impl PinchKind {
    fn word(self) -> &'static str {
        match self {
            PinchKind::Pinch => "pinch",
            PinchKind::Spread => "spread",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PinchEvent {
    Began {
        serial: u32,
        kind: PinchKind,
        monitor: String,
    },
    Ended {
        serial: u32,
    },
}

impl PinchEvent {
    pub(super) fn heard(line: &[u8]) -> Option<PinchEvent> {
        let said = str::from_utf8(line.strip_prefix(EVENT)?).ok()?.trim_end();
        let (what, rest) = said.split_once(',')?;
        let (serial, monitor) = rest.split_once(',').unwrap_or((rest, ""));
        let serial = serial.parse().ok()?;
        let kind = match what {
            "begin" => PinchKind::Pinch,
            "spread" => PinchKind::Spread,
            "end" => return Some(PinchEvent::Ended { serial }),
            _ => return None,
        };
        (!monitor.is_empty()).then(|| PinchEvent::Began {
            serial,
            kind,
            monitor: monitor.to_owned(),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Pinch {
    serial: u32,
    kind: PinchKind,
    monitor: String,
    down: bool,
}

impl Pinch {
    pub(super) fn follow(&mut self, event: PinchEvent) -> bool {
        match event {
            PinchEvent::Began {
                serial,
                kind,
                monitor,
            } => {
                *self = Pinch {
                    serial,
                    kind,
                    monitor,
                    down: true,
                };
                true
            }
            PinchEvent::Ended { serial } if serial == self.serial && self.down => {
                self.down = false;
                true
            }
            PinchEvent::Ended { .. } => false,
        }
    }

    pub(super) fn json(&self) -> Value {
        json!({
            "serial": self.serial,
            "kind": self.kind.word(),
            "monitor": self.monitor,
            "down": self.down,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown_after(lines: &[&str]) -> Value {
        let mut pinch = Pinch::default();
        for line in lines {
            if let Some(event) = PinchEvent::heard(line.as_bytes()) {
                pinch.follow(event);
            }
        }
        pinch.json()
    }

    #[test]
    fn a_pinch_in_is_down_on_its_monitor() {
        assert_eq!(
            shown_after(&["marspinch>>begin,7,eDP-1\n"]),
            json!({"serial": 7, "kind": "pinch", "monitor": "eDP-1", "down": true})
        );
    }

    #[test]
    fn a_spread_with_the_overview_open_says_so() {
        assert_eq!(
            shown_after(&["marspinch>>spread,12,DP-3"])["kind"],
            "spread"
        );
    }

    #[test]
    fn the_end_lifts_only_its_own_gesture() {
        assert_eq!(
            shown_after(&["marspinch>>begin,7,eDP-1", "marspinch>>end,6"])["down"],
            true
        );
        assert_eq!(
            shown_after(&[
                "marspinch>>begin,7,eDP-1",
                "workspace>>2",
                "marspinch>>end,7"
            ]),
            json!({"serial": 7, "kind": "pinch", "monitor": "eDP-1", "down": false})
        );
    }

    #[test]
    fn a_gesture_begun_and_ended_in_one_batch_still_shows_its_serial() {
        let shown = shown_after(&[
            "marspinch>>begin,7,eDP-1",
            "marspinch>>end,7",
            "marspinch>>spread,8,eDP-1",
            "marspinch>>end,8",
        ]);
        assert_eq!(
            (
                shown["serial"].clone(),
                shown["kind"].clone(),
                shown["down"].clone()
            ),
            (json!(8), json!("spread"), json!(false))
        );
    }

    #[test]
    fn lines_that_name_no_gesture_are_not_heard() {
        for line in [
            "marspinch>>begin,seven,eDP-1",
            "marspinch>>begin,7",
            "marspinch>>wiggle,7,eDP-1",
            "marspinch>>end",
            "marsdrag>>end,dropped",
        ] {
            assert_eq!(PinchEvent::heard(line.as_bytes()), None, "{line}");
        }
    }
}
