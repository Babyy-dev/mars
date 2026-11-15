use serde_json::json;

use super::ONE_OF_MANY;
use super::sources::Sink;
use super::sources::Sound;
use super::sources::Sources;
use super::toggle;
use crate::modules::launcher::act::Act;
use crate::modules::launcher::act::LevelAct;
use crate::modules::launcher::things::Thing;
use crate::util::py;

pub(super) const WORDS: &str = "sound audio volume speaker speakers output";
const MIC_WORDS: &str = "microphone mic input mute unmute";
const GLYPH_MUTED: &str = "\u{eee8}";
const GLYPH_VOLUME_MID: &str = "\u{f027}";
const GLYPH_VOLUME_HIGH: &str = "\u{f028}";
const GLYPH_MIC: &str = "\u{F036C}";
const GLYPH_MIC_OFF: &str = "\u{F036D}";

pub(super) fn things(sources: &dyn Sources) -> Vec<Thing> {
    let Some(sound) = sources.sound() else {
        return vec![];
    };
    let mut found = vec![
        mute_thing(sound.muted),
        mute_stated(sound.muted),
        volume_thing(&sound),
        mic_thing(sound.mic_muted),
        mic_stated(sound.mic_muted),
    ];
    found.extend(
        sound
            .sinks
            .iter()
            .filter(|sink| sink.offered && Some(&sink.id) != sound.default_sink.as_ref())
            .map(sink_thing),
    );
    found
}

fn mute_thing(muted: bool) -> Thing {
    let title = if muted { "Unmute" } else { "Mute" };
    Thing::new(
        title.to_string(),
        "Sound",
        &format!("{WORDS} mute unmute silence quiet"),
    )
    .glyph(if muted {
        GLYPH_VOLUME_HIGH
    } else {
        GLYPH_MUTED
    })
    .verbs(if muted {
        &["unmute", "on"]
    } else {
        &["mute", "off"]
    })
    .key("mute".into())
    .act(Act::command(
        "audio.set",
        json!({"kind": "sink", "mute": !muted}),
    ))
}

fn mute_stated(muted: bool) -> Thing {
    let title = if muted {
        "Sound Is Already Muted"
    } else {
        "Sound Isn't Muted"
    };
    toggle::stated(title, "Sound", &format!("{WORDS} mute unmute"), "mute")
        .glyph(if muted {
            GLYPH_MUTED
        } else {
            GLYPH_VOLUME_HIGH
        })
        .verbs(&[if muted { "mute" } else { "unmute" }])
}

fn volume_thing(sound: &Sound) -> Thing {
    Thing::new(
        "Volume".into(),
        "Sound",
        &format!("{WORDS} loud louder quieter level"),
    )
    .glyph(GLYPH_VOLUME_MID)
    .level(Some(py::round(sound.volume * 100.0)), LevelAct::Volume)
    .key("volume".into())
    .act(Act::open_panel("sound", &[]))
}

fn mic_thing(muted: bool) -> Thing {
    let title = if muted {
        "Unmute Microphone"
    } else {
        "Mute Microphone"
    };
    Thing::new(title.to_string(), "Sound", MIC_WORDS)
        .glyph(if muted { GLYPH_MIC } else { GLYPH_MIC_OFF })
        .verbs(if muted {
            &["unmute", "on"]
        } else {
            &["mute", "off"]
        })
        .key("mic".into())
        .act(Act::command(
            "audio.set",
            json!({"kind": "source", "mute": !muted}),
        ))
}

fn mic_stated(muted: bool) -> Thing {
    let title = if muted {
        "Microphone Is Already Muted"
    } else {
        "Microphone Isn't Muted"
    };
    toggle::stated(title, "Sound", MIC_WORDS, "mic")
        .glyph(if muted { GLYPH_MIC_OFF } else { GLYPH_MIC })
        .verbs(&[if muted { "mute" } else { "unmute" }])
}

fn sink_thing(sink: &Sink) -> Thing {
    Thing::new(
        format!("Play Sound on {}", sink.label),
        "Sound",
        &format!("{WORDS} {} {}", sink.label, sink.icon),
    )
    .glyph(GLYPH_VOLUME_HIGH)
    .weight(ONE_OF_MANY)
    .key(format!("sink:{}", sink.name))
    .act(Act::command(
        "audio.default",
        json!({"kind": "sink", "name": sink.name}),
    ))
}
