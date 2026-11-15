use serde_json::json;

use super::sources::Sources;
use crate::modules::launcher::act::Act;
use crate::modules::launcher::things::Thing;

const WORDS: &str = "music song media track player playing";
const GLYPH_PLAY: &str = "\u{F040A}";
const GLYPH_PAUSE: &str = "\u{F03E4}";
const GLYPH_NEXT: &str = "\u{F04AD}";
const GLYPH_PREVIOUS: &str = "\u{F04AE}";

pub(super) fn things(sources: &dyn Sources) -> Vec<Thing> {
    let Some(media) = sources.media() else {
        return vec![];
    };
    let words = format!("{WORDS} {}", media.song);
    let playing = media.playing;
    let control = |command: &str| Act::command("media.control", json!({"cmd": command}));
    vec![
        Thing::new(
            if playing { "Pause" } else { "Play" }.to_string(),
            "Media",
            &format!("{words} pause play resume"),
        )
        .glyph(if playing { GLYPH_PAUSE } else { GLYPH_PLAY })
        .sub(media.song.clone())
        .verbs(&[if playing { "pause" } else { "play" }])
        .key("media".into())
        .act(control("play-pause")),
        Thing::new(
            if playing {
                "Already Playing"
            } else {
                "Already Paused"
            }
            .to_string(),
            "Media",
            &format!("{words} pause play"),
        )
        .glyph(if playing { GLYPH_PLAY } else { GLYPH_PAUSE })
        .sub(media.song.clone())
        .verbs(&[if playing { "play" } else { "pause" }])
        .stated()
        .key("media-stated".into()),
        Thing::new("Next Track".into(), "Media", &format!("{words} next skip"))
            .glyph(GLYPH_NEXT)
            .sub(media.song.clone())
            .verbs(&["next"])
            .key("next".into())
            .act(control("next")),
        Thing::new(
            "Previous Track".into(),
            "Media",
            &format!("{words} previous back"),
        )
        .glyph(GLYPH_PREVIOUS)
        .sub(media.song)
        .verbs(&["previous"])
        .key("previous".into())
        .act(control("previous")),
    ]
}
