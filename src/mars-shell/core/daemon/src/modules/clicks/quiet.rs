use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Quiet {
    session_locked: bool,
    game_mode_mutes: bool,
}

impl Quiet {
    #[must_use]
    pub(super) fn from_topics(session: Option<&Value>, gamemode: Option<&Value>) -> Quiet {
        let flag = |topic: Option<&Value>, name: &str| {
            topic
                .and_then(|topic| topic.get(name)?.as_bool())
                .unwrap_or(false)
        };
        Quiet {
            session_locked: flag(session, "locked"),
            game_mode_mutes: flag(gamemode, "mutes_clicks"),
        }
    }

    #[must_use]
    pub(super) fn is_quiet(self) -> bool {
        self.session_locked || self.game_mode_mutes
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn missing_topics_and_false_flags_are_not_quiet() {
        assert!(!Quiet::from_topics(None, None).is_quiet());
        let open = json!({"locked": false});
        let idle = json!({"mutes_clicks": false, "on": true});
        assert!(!Quiet::from_topics(Some(&open), Some(&idle)).is_quiet());
    }

    #[test]
    fn either_reason_alone_is_quiet() {
        let locked = json!({"locked": true});
        let muted = json!({"mutes_clicks": true});
        assert!(Quiet::from_topics(Some(&locked), None).is_quiet());
        assert!(Quiet::from_topics(None, Some(&muted)).is_quiet());
        assert!(Quiet::from_topics(Some(&locked), Some(&muted)).is_quiet());
    }

    #[test]
    fn only_the_mutes_clicks_flag_counts() {
        let playing = json!({"on": true, "holds_notifications": true, "mutes_clicks": false});
        assert!(!Quiet::from_topics(None, Some(&playing)).is_quiet());
    }
}
