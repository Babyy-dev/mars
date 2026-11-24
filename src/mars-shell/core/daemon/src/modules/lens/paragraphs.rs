use super::ocr::Word;
use super::picture::{Picture, PixelArea, whole};
use super::resample::Filter;

const COLUMN_GAP: f64 = 2.5;
const OVERLAP_ABOVE: f64 = -0.3;
const LINE_GAP: f64 = 0.8;
const SIZE_LOW: f64 = 0.6;
const SIZE_HIGH: f64 = 1.6;
const RING: usize = 4;
const RING_FALLBACK: usize = 8;
const INNER_WIDTH: usize = 160;
const INNER_HEIGHT: usize = 40;
const TEXT_RANK: f64 = 0.95;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Bounds {
    pub(super) fn centre_x(&self) -> f64 {
        f64::midpoint(self.left, self.right)
    }

    pub(super) fn centre_y(&self) -> f64 {
        f64::midpoint(self.top, self.bottom)
    }

    fn of(word: &Word) -> Bounds {
        Bounds {
            left: word.x,
            top: word.y,
            right: word.right(),
            bottom: word.bottom(),
        }
    }

    fn take_in(&mut self, other: Bounds) {
        self.left = self.left.min(other.left);
        self.top = self.top.min(other.top);
        self.right = self.right.max(other.right);
        self.bottom = self.bottom.max(other.bottom);
    }
}

struct Run<'words> {
    bounds: Bounds,
    height: f64,
    words: Vec<&'words Word>,
}

fn runs(words: &[Word]) -> Vec<Run<'_>> {
    let mut out: Vec<Run> = Vec::new();
    let mut previous: Option<&Word> = None;
    for word in words {
        let starts = match (previous, out.last()) {
            (Some(prev), Some(run)) => {
                word.line != prev.line
                    || word.x - run.bounds.right > COLUMN_GAP * word.h.max(prev.h)
                    || word.x < prev.x
            }
            _ => true,
        };
        if starts {
            out.push(Run {
                bounds: Bounds::of(word),
                height: word.h,
                words: vec![word],
            });
        } else if let Some(run) = out.last_mut() {
            run.bounds.take_in(Bounds::of(word));
            run.height = run.height.max(word.h);
            run.words.push(word);
        }
        previous = Some(word);
    }
    out
}

pub(super) struct Paragraph<'words> {
    pub bounds: Bounds,
    pub words: Vec<&'words Word>,
    last_height: f64,
    last_left: f64,
    last_right: f64,
    last_bottom: f64,
}

impl Paragraph<'_> {
    fn takes(&self, run: &Run) -> Option<f64> {
        let gap = run.bounds.top - self.last_bottom;
        let overlap = run.bounds.right.min(self.last_right) - run.bounds.left.max(self.last_left);
        let size = run.height / self.last_height;
        let close =
            gap >= OVERLAP_ABOVE * run.height && gap <= LINE_GAP * run.height.max(self.last_height);
        (close && overlap > 0.0 && size > SIZE_LOW && size < SIZE_HIGH).then_some(gap)
    }
}

#[must_use]
pub(super) fn paragraphs(words: &[Word]) -> Vec<Paragraph<'_>> {
    let mut lines = runs(words);
    lines.sort_by(|a, b| {
        (a.bounds.top, a.bounds.left)
            .partial_cmp(&(b.bounds.top, b.bounds.left))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out: Vec<Paragraph> = Vec::new();
    for run in lines {
        let mut best: Option<(usize, f64)> = None;
        for (i, paragraph) in out.iter().enumerate() {
            if let Some(gap) = paragraph.takes(&run)
                && best.is_none_or(|(_, nearest)| gap < nearest)
            {
                best = Some((i, gap));
            }
        }
        let Some((i, _)) = best else {
            out.push(Paragraph {
                bounds: run.bounds,
                last_height: run.height,
                last_left: run.bounds.left,
                last_right: run.bounds.right,
                last_bottom: run.bounds.bottom,
                words: run.words,
            });
            continue;
        };
        let paragraph = &mut out[i];
        paragraph.bounds.left = paragraph.bounds.left.min(run.bounds.left);
        paragraph.bounds.right = paragraph.bounds.right.max(run.bounds.right);
        paragraph.bounds.bottom = paragraph.bounds.bottom.max(run.bounds.bottom);
        paragraph.last_height = run.height;
        paragraph.last_left = run.bounds.left;
        paragraph.last_right = run.bounds.right;
        paragraph.last_bottom = run.bounds.bottom;
        paragraph.words.extend(run.words);
    }
    out
}

pub(super) struct Colours {
    pub ground: [u8; 3],
    pub ink: [u8; 3],
}

fn ring_pixels(picture: &Picture, area: PixelArea) -> Vec<[u8; 3]> {
    let PixelArea {
        left,
        top,
        right,
        bottom,
    } = area;
    let strips = [
        (left, top.saturating_sub(RING), right, top),
        (left, bottom, right, (bottom + RING).min(picture.height)),
        (left.saturating_sub(RING), top, left, bottom),
        (right, top, (right + RING).min(picture.width), bottom),
    ];
    let mut out = Vec::new();
    for (l, t, r, b) in strips {
        for y in t..b {
            for x in l..r {
                out.push(picture.pixel(x, y));
            }
        }
    }
    out
}

fn distance(a: [u8; 3], b: [u8; 3]) -> u32 {
    a.iter().zip(b).map(|(x, y)| u32::from(x.abs_diff(y))).sum()
}

#[must_use]
pub(super) fn colours(picture: &Picture, area: PixelArea) -> Colours {
    let area = PixelArea {
        left: area.left.min(picture.width),
        top: area.top.min(picture.height),
        right: area.right.min(picture.width),
        bottom: area.bottom.min(picture.height),
    };
    let inside = picture.crop(area);
    let mut ring = ring_pixels(picture, area);
    if ring.is_empty() && inside.width > 0 && inside.height > 0 {
        let small = inside.resized(RING_FALLBACK, RING_FALLBACK, Filter::Bicubic);
        ring = (0..RING_FALLBACK * RING_FALLBACK)
            .map(|i| small.pixel(i % RING_FALLBACK, i / RING_FALLBACK))
            .collect();
    }
    let ground = std::array::from_fn(|channel| {
        let mut levels: Vec<u8> = ring.iter().map(|p| p[channel]).collect();
        levels.sort_unstable();
        levels.get(levels.len() / 2).copied().unwrap_or(0)
    });
    let ink = if inside.width == 0 || inside.height == 0 {
        ground.map(|level| u8::MAX - level)
    } else {
        let small = inside.resized(
            inside.width.min(INNER_WIDTH),
            inside.height.min(INNER_HEIGHT),
            Filter::Bicubic,
        );
        let mut pixels: Vec<[u8; 3]> = (0..small.width * small.height)
            .map(|i| small.pixel(i % small.width, i / small.width))
            .collect();
        pixels.sort_by_key(|p| distance(*p, ground));
        pixels[whole(pixels.len() as f64 * TEXT_RANK)]
    };
    Colours { ground, ink }
}

#[cfg(test)]
mod tests {
    use super::super::ocr::TextLine;
    use super::*;

    fn word(x: f64, y: f64, line: i64) -> Word {
        Word {
            text: "w".into(),
            x,
            y,
            w: 40.0,
            h: 10.0,
            line: TextLine {
                block: 1,
                paragraph: 1,
                line,
            },
        }
    }

    #[test]
    fn close_lines_make_one_paragraph_and_a_far_one_another() {
        let words = [word(0.0, 0.0, 1), word(0.0, 14.0, 2), word(0.0, 80.0, 3)];
        let found = paragraphs(&words);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].words.len(), 2);
        assert!((found[0].bounds.bottom - 24.0).abs() < 1e-9);
    }

    #[test]
    fn two_columns_on_one_line_split() {
        let words = [word(0.0, 0.0, 1), word(300.0, 0.0, 1)];
        assert_eq!(paragraphs(&words).len(), 2);
    }

    #[test]
    fn text_colour_stands_out_from_its_ground() {
        let mut rgb = vec![255; 20 * 20 * 3];
        for y in 8..12 {
            for x in 6..14 {
                let at = (y * 20 + x) * 3;
                rgb[at..at + 3].copy_from_slice(&[10, 20, 30]);
            }
        }
        let picture = Picture {
            width: 20,
            height: 20,
            rgb,
        };
        let area = PixelArea {
            left: 5,
            top: 5,
            right: 15,
            bottom: 15,
        };
        let found = colours(&picture, area);
        assert_eq!(found.ground, [255, 255, 255]);
        assert!(found.ink[0] < 128);
    }
}
