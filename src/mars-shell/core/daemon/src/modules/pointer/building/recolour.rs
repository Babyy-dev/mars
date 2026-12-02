use crate::util::colour;

const STAND_IN_FILL: Rgb = Rgb {
    red: 0x00,
    green: 0xff,
    blue: 0x00,
};
const STAND_IN_OUTLINE: Rgb = Rgb {
    red: 0x00,
    green: 0x00,
    blue: 0xff,
};
const STAND_IN_RING: Rgb = Rgb {
    red: 0xff,
    green: 0x00,
    blue: 0x00,
};
const HEX_DIGITS: usize = "RRGGBB".len();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::modules::pointer) struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::modules::pointer) struct Recolour {
    pub fill: Rgb,
    pub outline: Rgb,
    pub ring: Rgb,
}

impl Rgb {
    fn hex(self) -> String {
        colour::hex([self.red, self.green, self.blue])
    }

    fn from_hex_digits(digits: &str) -> Option<Rgb> {
        let channel = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
        Some(Rgb {
            red: channel(0)?,
            green: channel(2)?,
            blue: channel(4)?,
        })
    }
}

impl Recolour {
    fn replacement(&self, stand_in: Rgb) -> Option<Rgb> {
        match stand_in {
            STAND_IN_FILL => Some(self.fill),
            STAND_IN_OUTLINE => Some(self.outline),
            STAND_IN_RING => Some(self.ring),
            _ => None,
        }
    }
}

#[must_use]
pub(in crate::modules::pointer) fn holds_stand_ins(svg_text: &str) -> bool {
    let colours: Vec<Rgb> = hex_colours(svg_text).map(|found| found.colour).collect();
    colours.contains(&STAND_IN_FILL) && colours.contains(&STAND_IN_OUTLINE)
}

#[must_use]
pub(in crate::modules::pointer) fn recoloured(svg_text: &str, recolour: &Recolour) -> String {
    let mut text = String::with_capacity(svg_text.len());
    let mut copied_up_to = 0;
    for found in hex_colours(svg_text) {
        let Some(replacement) = recolour.replacement(found.colour) else {
            continue;
        };
        text.push_str(&svg_text[copied_up_to..found.at]);
        text.push_str(&replacement.hex());
        copied_up_to = found.at + 1 + HEX_DIGITS;
    }
    text.push_str(&svg_text[copied_up_to..]);
    text
}

struct FoundColour {
    at: usize,
    colour: Rgb,
}

fn hex_colours(svg_text: &str) -> impl Iterator<Item = FoundColour> + '_ {
    svg_text
        .match_indices('#')
        .filter_map(|(at, _)| hex_colour_at(svg_text, at))
}

fn hex_colour_at(svg_text: &str, at: usize) -> Option<FoundColour> {
    let digits_start = at + 1;
    let digits = svg_text.get(digits_start..digits_start + HEX_DIGITS)?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let next = svg_text.as_bytes().get(digits_start + HEX_DIGITS);
    if next.is_some_and(u8::is_ascii_hexdigit) {
        return None;
    }
    let colour = Rgb::from_hex_digits(digits)?;
    Some(FoundColour { at, colour })
}
