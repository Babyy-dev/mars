use super::key_combo::{COMBO_SEPARATOR, Modifier};

const GESTURE: &str = "gesture:";
const MOTIONS: [(&str, &str); 7] = [
    ("up", "↑"),
    ("down", "↓"),
    ("left", "←"),
    ("right", "→"),
    ("horizontal", "← →"),
    ("vertical", "↑ ↓"),
    ("pinch", "Pinch"),
];

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Gesture {
    pub(super) held: Vec<String>,
    pub(super) motion: String,
}

impl Gesture {
    #[must_use]
    pub(super) fn of(keys: &str) -> Option<Gesture> {
        let (modifiers, gesture) = keys.split_once(GESTURE)?;
        let (fingers, direction) = gesture.split_once(':')?;
        let fingers: u32 = fingers.parse().ok()?;
        let mut held: Vec<String> = modifiers
            .split(COMBO_SEPARATOR)
            .filter(|m| !m.is_empty())
            .map(|m| m.parse().map_or(m, |held: Modifier| held.cap()).to_string())
            .collect();
        held.push(format!("{fingers} fingers"));
        let motion = MOTIONS
            .iter()
            .find(|(name, _)| *name == direction)
            .map_or(direction, |(_, shown)| shown);
        Some(Gesture {
            held,
            motion: motion.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gesture_is_its_modifiers_fingers_and_motion() {
        let swipe = Gesture::of("SUPER+gesture:3:up").expect("a gesture");
        assert_eq!(swipe.held, vec!["Super", "3 fingers"]);
        assert_eq!(swipe.motion, "↑");
        let sideways = Gesture::of("gesture:3:horizontal").expect("a gesture");
        assert_eq!(sideways.held, vec!["3 fingers"]);
        assert_eq!(sideways.motion, "← →");
        assert_eq!(
            Gesture::of("SUPER+gesture:2:pinch").map(|g| g.motion),
            Some("Pinch".into())
        );
    }

    #[test]
    fn keys_are_not_gestures() {
        assert!(Gesture::of("SUPER+w").is_none());
    }
}
