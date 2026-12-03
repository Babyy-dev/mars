use super::data::Emoji;
use crate::util::charset::Charset;
use crate::util::fontconfig;

const EMOJI_FAMILY: &str = "emoji";
const EMOJI_LANGUAGE: &str = "und-zsye";

pub(super) async fn system_emoji_face() -> Option<Charset> {
    let face = match fontconfig::resolved_face(EMOJI_FAMILY).await {
        Ok(face) => face,
        Err(error) => {
            log::warn!(
                "emoji: every emoji is offered, fontconfig couldn't say what the emoji font draws: {error}"
            );
            return None;
        }
    };
    if !face.has_language(EMOJI_LANGUAGE) {
        log::info!("emoji: every emoji is offered, the system has no emoji font");
        return None;
    }
    Some(face.charset)
}

fn is_joiner(scalar: char) -> bool {
    matches!(
        scalar,
        '\u{200d}' | '\u{fe0e}' | '\u{fe0f}' | '\u{20e3}' | '\u{e0020}'..='\u{e007f}'
    )
}

fn draws(face: &Charset, glyph: &str) -> bool {
    glyph
        .chars()
        .all(|scalar| is_joiner(scalar) || face.covers(scalar))
}

#[must_use]
pub(super) fn drawable(listed: Vec<Emoji>, face: Option<&Charset>) -> Vec<Emoji> {
    let Some(face) = face else {
        return listed;
    };
    listed
        .into_iter()
        .filter(|emoji| draws(face, &emoji.base))
        .map(|mut emoji| {
            if !emoji.tones.iter().all(|tone| draws(face, tone)) {
                emoji.tones.clear();
            }
            emoji
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::emoji::data;

    const ROWS: &str = "\u{1f600}\tsmileys-emotion\tface-smiling\tgrinning face\tsmile\t\n\
        \u{1f525}\ttravel-places\tsky-weather\tfire\tflame\t\n\
        \u{1f44b}\tpeople-body\thand-fingers-open\twaving hand\thello\t\
        \u{1f44b}\u{1f3fb} \u{1f44b}\u{1f3fc} \u{1f44b}\u{1f3fd} \u{1f44b}\u{1f3fe} \u{1f44b}\u{1f3ff}\n\
        1\u{fe0f}\u{20e3}\tsymbols\tkeycap\tkeycap: 1\tnumber\t\n\
        \u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}\tflags\tsubdivision-flag\tflag: Scotland\tscotland\t\n\
        \u{1f43b}\u{200d}\u{2744}\u{fe0f}\tanimals-nature\tanimal-mammal\tpolar bear\tbear\t\n";

    fn names(emoji: &[Emoji]) -> Vec<&str> {
        emoji.iter().map(|emoji| emoji.name.as_str()).collect()
    }

    fn drawn_by(charset: &str) -> Vec<Emoji> {
        let face: Charset = charset.parse().unwrap();
        drawable(data::load_emoji(ROWS), Some(&face))
    }

    #[test]
    fn an_emoji_the_face_cannot_draw_is_left_out() {
        let drawn = drawn_by("31 1f600 1f44b 1f3fb-1f3ff 1f3f4 1f43b 2744");
        assert_eq!(
            names(&drawn),
            [
                "grinning face",
                "waving hand",
                "keycap: 1",
                "flag: Scotland",
                "polar bear"
            ]
        );
    }

    #[test]
    fn joiners_selectors_keycaps_and_tags_need_no_glyph_of_their_own() {
        let drawn = drawn_by("31 1f3f4 1f43b 2744");
        assert_eq!(names(&drawn), ["keycap: 1", "flag: Scotland", "polar bear"]);
    }

    #[test]
    fn tones_stay_only_when_the_face_draws_all_five() {
        let all_tones = drawn_by("1f44b 1f3fb-1f3ff");
        assert_eq!(all_tones[0].tones.len(), 5);
        let four_tones = drawn_by("1f44b 1f3fb-1f3fe");
        assert_eq!(names(&four_tones), ["waving hand"]);
        assert!(four_tones[0].tones.is_empty());
    }

    #[test]
    fn with_no_known_face_every_emoji_is_offered_whole() {
        let offered = drawable(data::load_emoji(ROWS), None);
        assert_eq!(offered.len(), 6);
        assert_eq!(offered[2].tones.len(), 5);
    }
}
