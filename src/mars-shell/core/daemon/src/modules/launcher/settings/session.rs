use serde_json::json;

use crate::modules::launcher::act::Act;
use crate::modules::launcher::things::Thing;

const GLYPH_HIBERNATE: &str = "\u{F0717}";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ends {
    Nothing,
    WhatIsRunning,
}

struct SessionAction {
    label: &'static str,
    glyph: &'static str,
    verb: &'static str,
    words: &'static str,
    ends: Ends,
}

const ACTIONS: [SessionAction; 5] = [
    SessionAction {
        label: "Lock",
        glyph: "\u{F033E}",
        verb: "session.lock",
        words: "lock screen",
        ends: Ends::Nothing,
    },
    SessionAction {
        label: "Sleep",
        glyph: "\u{F0904}",
        verb: "session.sleep",
        words: "sleep suspend",
        ends: Ends::Nothing,
    },
    SessionAction {
        label: "Log out",
        glyph: "\u{F0343}",
        verb: "session.logout",
        words: "log out logout sign out",
        ends: Ends::WhatIsRunning,
    },
    SessionAction {
        label: "Restart",
        glyph: "\u{F0709}",
        verb: "session.reboot",
        words: "restart reboot",
        ends: Ends::WhatIsRunning,
    },
    SessionAction {
        label: "Shut down",
        glyph: "\u{F0425}",
        verb: "session.poweroff",
        words: "shut down shutdown power off poweroff",
        ends: Ends::WhatIsRunning,
    },
];

pub(super) fn things() -> Vec<Thing> {
    let mut found: Vec<Thing> = ACTIONS.iter().map(action_thing).collect();
    found.push(
        Thing::new(
            "Hibernate".into(),
            "Session",
            "hibernate hibernation flight plane suspend to disk",
        )
        .glyph(GLYPH_HIBERNATE)
        .confirm("Hibernate now? Enter again to hibernate".into())
        .key("session:Hibernate".into())
        .act(Act::command("session.hibernate", json!({}))),
    );
    found
}

fn action_thing(action: &SessionAction) -> Thing {
    let label = action.label;
    let thing = Thing::new(label.to_string(), "Session", action.words)
        .glyph(action.glyph)
        .key(format!("session:{label}"))
        .act(Act::command(action.verb, json!({})));
    match action.ends {
        Ends::Nothing => thing,
        Ends::WhatIsRunning => thing.confirm(format!(
            "{label} now? Enter again to {}",
            label.to_lowercase()
        )),
    }
}
