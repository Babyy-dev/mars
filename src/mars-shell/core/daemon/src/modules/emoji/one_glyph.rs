use harfrust::Buffer;
use harfrust::BufferFlags;
use harfrust::ClusterLevel;
use harfrust::Font;
use harfrust::GlyphInfo;
use harfrust::ShapeOptions;
use harfrust::ShaperFont;

use super::data::Emoji;

const MISSING_GLYPH: u32 = 0;

fn is_unused_presentation_selector(emoji: &str, glyph: &GlyphInfo) -> bool {
    matches!(
        emoji[glyph.cluster as usize..].chars().next(),
        Some('\u{fe0e}' | '\u{fe0f}')
    )
}

fn draws_as_one_glyph(shaper: &ShaperFont<'_, '_>, emoji: &str) -> bool {
    let mut buffer = Buffer::new();
    buffer.push_str(emoji);
    buffer.guess_segment_properties();
    buffer.set_flags(BufferFlags::PRESERVE_DEFAULT_IGNORABLES);
    buffer.set_cluster_level(ClusterLevel::Characters);
    harfrust::shape(shaper, &mut buffer, ShapeOptions::default())
        .expect("a fresh buffer with a guessed direction shapes with the default shaper");
    let mut drawn = buffer
        .glyph_infos()
        .iter()
        .filter(|glyph| !is_unused_presentation_selector(emoji, glyph));
    matches!(
        (drawn.next(), drawn.next()),
        (Some(glyph), None) if glyph.glyph_id != MISSING_GLYPH
    )
}

#[must_use]
pub(super) fn drawn_whole(listed: Vec<Emoji>, font: &Font) -> Vec<Emoji> {
    let shaper = ShaperFont::new(font);
    listed
        .into_iter()
        .filter(|emoji| draws_as_one_glyph(&shaper, &emoji.base))
        .map(|mut emoji| {
            if !emoji
                .tones
                .iter()
                .all(|tone| draws_as_one_glyph(&shaper, tone))
            {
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

    const FEW_EMOJI_FONT: &[u8] = include_bytes!("../../../tests/fixtures/emoji/few-emoji.ttf");

    const ROWS: &str = "\u{1f600}\tsmileys-emotion\tface-smiling\tgrinning face\tsmile\t\n\
        \u{1f431}\tanimals-nature\tanimal-mammal\tcat face\tcat\t\n\
        \u{2764}\u{fe0f}\tsmileys-emotion\theart\tred heart\tlove\t\n\
        \u{1f415}\u{200d}\u{1f9ba}\tanimals-nature\tanimal-mammal\tservice dog\tdog\t\n\
        \u{1f1ef}\u{1f1f5}\tflags\tcountry-flag\tflag: Japan\tjapan\t\n\
        \u{1f3f3}\u{fe0f}\u{200d}\u{1f308}\tflags\tflag\trainbow flag\tpride\t\n\
        1\u{fe0f}\u{20e3}\tsymbols\tkeycap\tkeycap: 1\tone\t\n\
        \u{1f426}\u{200d}\u{1f525}\tanimals-nature\tanimal-bird\tphoenix\tfire\t\n\
        \u{1f1eb}\u{1f1f7}\tflags\tcountry-flag\tflag: France\tfrance\t\n\
        \u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}\tflags\tsubdivision-flag\tflag: England\tengland\t\n\
        \u{1f44b}\tpeople-body\thand-fingers-open\twaving hand\thello\t\
        \u{1f44b}\u{1f3fb} \u{1f44b}\u{1f3fc} \u{1f44b}\u{1f3fd} \u{1f44b}\u{1f3fe} \u{1f44b}\u{1f3ff}\n\
        \u{1f44d}\tpeople-body\thand-fingers-closed\tthumbs up\tyes\t\
        \u{1f44d}\u{1f3fb} \u{1f44d}\u{1f3fc} \u{1f44d}\u{1f3fd} \u{1f44d}\u{1f3fe} \u{1f44d}\u{1f3ff}\n";

    fn drawn() -> Vec<Emoji> {
        let font = Font::new(FEW_EMOJI_FONT, 0).unwrap();
        drawn_whole(data::load_emoji(ROWS), &font)
    }

    fn drawn_named(name: &str) -> Option<Emoji> {
        drawn().into_iter().find(|emoji| emoji.name == name)
    }

    #[test]
    fn an_emoji_the_font_has_is_drawn_and_one_it_lacks_is_left_out() {
        assert!(drawn_named("grinning face").is_some());
        assert!(drawn_named("cat face").is_none());
    }

    #[test]
    fn a_presentation_selector_the_font_leaves_alone_still_counts_as_drawn() {
        assert!(drawn_named("red heart").is_some());
    }

    #[test]
    fn a_presentation_selector_the_font_joins_across_still_counts_as_drawn() {
        assert!(drawn_named("rainbow flag").is_some());
        assert!(drawn_named("keycap: 1").is_some());
    }

    #[test]
    fn a_joined_emoji_the_font_has_one_glyph_for_is_drawn() {
        assert!(drawn_named("service dog").is_some());
        assert!(drawn_named("flag: Japan").is_some());
    }

    #[test]
    fn parts_the_font_has_no_single_glyph_for_are_left_out() {
        assert!(drawn_named("phoenix").is_none());
        assert!(drawn_named("flag: France").is_none());
    }

    #[test]
    fn a_flag_spelled_in_tag_characters_the_font_lacks_is_left_out() {
        assert!(drawn_named("flag: England").is_none());
    }

    #[test]
    fn tones_stay_only_when_the_font_draws_all_five() {
        assert!(drawn_named("waving hand").unwrap().tones.is_empty());
        assert_eq!(drawn_named("thumbs up").unwrap().tones.len(), 5);
    }
}
