use serde_json::Value;
use serde_json::json;

pub(super) const TOPIC: &str = "hypr.swipe";
const EVENT: &[u8] = b"marsswipe>>";

#[derive(Clone, Debug, PartialEq)]
pub(super) enum SwipeEvent {
    Moved {
        session: u64,
        monitor: String,
        from: u32,
        to: u32,
        shift: f64,
    },
    Over {
        monitor: String,
    },
}

impl SwipeEvent {
    pub(super) fn heard(line: &[u8]) -> Option<SwipeEvent> {
        let said = str::from_utf8(line.strip_prefix(EVENT)?).ok()?.trim_end();
        let fields: Vec<&str> = said.split(',').collect();
        match fields[..] {
            ["move", session, monitor, from, to, shift] => Some(SwipeEvent::Moved {
                session: session.parse().ok()?,
                monitor: monitor.to_owned(),
                from: from.parse().ok()?,
                to: to.parse().ok()?,
                shift: shift.parse().ok()?,
            }),
            ["end", monitor] => Some(SwipeEvent::Over {
                monitor: monitor.to_owned(),
            }),
            _ => None,
        }
    }

    pub(super) fn replaces(&self, earlier: &SwipeEvent) -> bool {
        matches!(
            (self, earlier),
            (SwipeEvent::Moved { session, .. }, SwipeEvent::Moved { session: before, .. })
                if session == before
        )
    }

    pub(super) fn json(&self) -> Value {
        match self {
            SwipeEvent::Moved {
                monitor,
                from,
                to,
                shift,
                ..
            } => {
                json!({"phase": "move", "monitor": monitor, "from": from, "to": to, "shift": shift})
            }
            SwipeEvent::Over { monitor } => json!({"phase": "end", "monitor": monitor}),
        }
    }
}

pub(super) fn split_at_over(events: &[SwipeEvent]) -> (&[SwipeEvent], &[SwipeEvent]) {
    let over = events
        .iter()
        .position(|event| matches!(event, SwipeEvent::Over { .. }))
        .unwrap_or(events.len());
    events.split_at(over)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(line: &str) -> Option<SwipeEvent> {
        SwipeEvent::heard(line.as_bytes())
    }

    fn said(line: &str) -> Value {
        heard(line).expect("a marsswipe line").json()
    }

    #[test]
    fn a_move_says_where_the_page_is() {
        assert_eq!(
            said("marsswipe>>move,4,eDP-1,3,2,-0.2500\n"),
            json!({"phase": "move", "monitor": "eDP-1", "from": 3, "to": 2, "shift": -0.25})
        );
    }

    #[test]
    fn a_page_stretched_past_its_neighbour_moves_more_than_one_page() {
        assert_eq!(said("marsswipe>>move,4,eDP-1,3,2,-1.0400")["shift"], -1.04);
    }

    #[test]
    fn the_end_names_its_monitor() {
        assert_eq!(
            said("marsswipe>>end,eDP-1"),
            json!({"phase": "end", "monitor": "eDP-1"})
        );
    }

    #[test]
    fn lines_that_name_no_swipe_are_not_heard() {
        for line in [
            "marsswipe>>move,4,eDP-1,3,2,far",
            "marsswipe>>move,4,eDP-1,3",
            "marsswipe>>spin,4,eDP-1",
            "marsswipe>>move,4,eDP-1,3,2,0.2,0.3",
            "marsswipe>>end,4,eDP-1",
            "marspinch>>begin,4,eDP-1",
            "workspace>>2",
        ] {
            assert_eq!(heard(line), None, "{line}");
        }
    }

    #[test]
    fn moves_before_the_end_go_first_and_the_rest_wait() {
        let events: Vec<SwipeEvent> = [
            "marsswipe>>move,4,eDP-1,3,2,0.9",
            "marsswipe>>end,eDP-1",
            "marsswipe>>move,5,eDP-1,2,1,0.1",
        ]
        .into_iter()
        .filter_map(heard)
        .collect();
        let (first, rest) = split_at_over(&events);
        assert_eq!(first, &events[..1]);
        assert_eq!(rest, &events[1..]);
        assert_eq!(split_at_over(&events[..1]), (&events[..1], &[][..]));
    }

    #[test]
    fn only_moves_of_one_session_replace_each_other() {
        let first = heard("marsswipe>>move,4,eDP-1,3,2,0.2").expect("a move");
        let replaces = |line: &str| heard(line).expect("a marsswipe line").replaces(&first);
        assert!(replaces("marsswipe>>move,4,eDP-1,3,2,0.3"));
        assert!(!replaces("marsswipe>>move,5,eDP-1,3,2,0.3"));
        assert!(!replaces("marsswipe>>end,eDP-1"));
    }
}
