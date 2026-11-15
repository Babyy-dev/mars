use super::ocr::Word;
use super::paragraphs::{self, Bounds};
use super::picture::{self, Grey, Picture, whole};
use super::resample::Filter;
use super::shot::Area;

const SMALL_WIDTH: usize = 360;
const FLAT_TOLERANCE: u8 = 14;
const FLAT_REACH: isize = 2;
const DETAIL_EDGE: u8 = 22;
const DETAIL_SPREAD: usize = 2;
const LEAST_SHARE: f64 = 0.0025;
const MOST_SHARE: f64 = 0.55;
const LEAST_SIDE: f64 = 20.0;
const PARAGRAPH_REACH: f64 = 8.0;

pub(super) struct SectionFinder {
    small: Picture,
    detail: Vec<bool>,
    to_small: f64,
    width: f64,
    height: f64,
}

fn edges(grey: &Grey) -> Vec<u8> {
    let (w, h) = (grey.width, grey.height);
    let mut out = grey.levels.clone();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let mut sum = 0i32;
            for dy in 0..3 {
                for dx in 0..3 {
                    let level = i32::from(grey.levels[(y + dy - 1) * w + x + dx - 1]);
                    sum += if dx == 1 && dy == 1 {
                        8 * level
                    } else {
                        -level
                    };
                }
            }
            out[y * w + x] = u8::try_from(sum.clamp(0, 255)).unwrap_or(u8::MAX);
        }
    }
    out
}

fn spread(marks: &[bool], width: usize, height: usize) -> Vec<bool> {
    let mut out = vec![false; marks.len()];
    for y in 0..height {
        for x in 0..width {
            let ys = y.saturating_sub(DETAIL_SPREAD)..=(y + DETAIL_SPREAD).min(height - 1);
            out[y * width + x] = ys.into_iter().any(|sy| {
                let xs = x.saturating_sub(DETAIL_SPREAD)..=(x + DETAIL_SPREAD).min(width - 1);
                xs.into_iter().any(|sx| marks[sy * width + sx])
            });
        }
    }
    out
}

fn flood(mask: &[bool], width: usize, height: usize, start: (usize, usize)) -> Option<Bounds> {
    let first = start.1 * width + start.0;
    if !mask[first] {
        return None;
    }
    let mut seen = vec![false; mask.len()];
    seen[first] = true;
    let mut stack = vec![first];
    let (mut left, mut top, mut right, mut bottom) = (start.0, start.1, start.0, start.1);
    while let Some(i) = stack.pop() {
        let (x, y) = (i % width, i / width);
        left = left.min(x);
        right = right.max(x);
        top = top.min(y);
        bottom = bottom.max(y);
        let neighbours = [
            (x > 0).then(|| i - 1),
            (x + 1 < width).then(|| i + 1),
            (y > 0).then(|| i - width),
            (y + 1 < height).then(|| i + width),
        ];
        for n in neighbours.into_iter().flatten() {
            if !seen[n] && mask[n] {
                seen[n] = true;
                stack.push(n);
            }
        }
    }
    Some(Bounds {
        left: left as f64,
        top: top as f64,
        right: (right + 1) as f64,
        bottom: (bottom + 1) as f64,
    })
}

fn colour_distance(a: [u8; 3], b: [u8; 3]) -> u32 {
    a.iter().zip(b).map(|(x, y)| u32::from(x.abs_diff(y))).sum()
}

impl SectionFinder {
    #[must_use]
    pub(super) fn new(picture: &Picture, width: f64, height: f64) -> SectionFinder {
        let small_height =
            whole((picture.height as f64 * SMALL_WIDTH as f64 / picture.width as f64).round())
                .max(1);
        let small = picture.resized(SMALL_WIDTH, small_height, Filter::Bilinear);
        let marks: Vec<bool> = edges(&small.grey())
            .into_iter()
            .map(|e| e > DETAIL_EDGE)
            .collect();
        SectionFinder {
            detail: spread(&marks, SMALL_WIDTH, small_height),
            small,
            to_small: SMALL_WIDTH as f64 / width,
            width,
            height,
        }
    }

    #[must_use]
    pub(super) fn find(&self, x: f64, y: f64, words: &[Word]) -> Option<Area> {
        let mut candidates = paragraphs_at(x, y, words);
        candidates.extend(self.region_at(x, y));
        candidates.into_iter().find(|area| self.usable(*area))
    }

    fn usable(&self, area: Area) -> bool {
        let share = area.w * area.h / (self.width * self.height);
        (LEAST_SHARE..=MOST_SHARE).contains(&share) && area.w >= LEAST_SIDE && area.h >= LEAST_SIDE
    }

    fn is_flat(&self, sx: usize, sy: usize) -> bool {
        let centre = self.small.pixel(sx, sy);
        for dy in -FLAT_REACH..=FLAT_REACH {
            for dx in -FLAT_REACH..=FLAT_REACH {
                let (Some(px), Some(py)) = (sx.checked_add_signed(dx), sy.checked_add_signed(dy))
                else {
                    continue;
                };
                if px >= self.small.width || py >= self.small.height {
                    continue;
                }
                let far = colour_distance(self.small.pixel(px, py), centre);
                if far > u32::from(FLAT_TOLERANCE) * 2 {
                    return false;
                }
            }
        }
        true
    }

    fn same_colour_as(&self, centre: [u8; 3]) -> Vec<bool> {
        self.small
            .rgb
            .chunks_exact(3)
            .map(|p| {
                let d = |c: usize| p[c].abs_diff(centre[c]);
                picture::luma(d(0), d(1), d(2)) <= FLAT_TOLERANCE
            })
            .collect()
    }

    fn region_at(&self, x: f64, y: f64) -> Option<Area> {
        let clamp = |v: f64, most: usize| whole(v).min(most - 1);
        let sx = clamp(x * self.to_small, self.small.width);
        let sy = clamp(y * self.to_small, self.small.height);
        let flat_mask;
        let mask = if self.is_flat(sx, sy) {
            flat_mask = self.same_colour_as(self.small.pixel(sx, sy));
            &flat_mask
        } else {
            &self.detail
        };
        let found = flood(mask, self.small.width, self.small.height, (sx, sy))?;
        let k = self.to_small;
        Some(Area {
            x: found.left / k,
            y: found.top / k,
            w: (found.right - found.left) / k,
            h: (found.bottom - found.top) / k,
        })
    }
}

fn paragraphs_at(x: f64, y: f64, words: &[Word]) -> Vec<Area> {
    let pad = PARAGRAPH_REACH;
    let mut hits: Vec<(bool, f64, Area)> = paragraphs::paragraphs(words)
        .into_iter()
        .map(|p| p.bounds)
        .filter(|b| {
            b.left - pad <= x && x <= b.right + pad && b.top - pad <= y && y <= b.bottom + pad
        })
        .map(|b| {
            let inside = b.left <= x && x <= b.right && b.top <= y && y <= b.bottom;
            let area = Area {
                x: b.left - pad,
                y: b.top - pad,
                w: b.right - b.left + 2.0 * pad,
                h: b.bottom - b.top + 2.0 * pad,
            };
            (!inside, (b.right - b.left) * (b.bottom - b.top), area)
        })
        .collect();
    hits.sort_by(|a, b| {
        (a.0, a.1)
            .partial_cmp(&(b.0, b.1))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    hits.into_iter().map(|(_, _, area)| area).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card_picture() -> Picture {
        let (w, h) = (720, 400);
        let mut rgb = vec![40; w * h * 3];
        for y in 100..300 {
            for x in 200..520 {
                let at = (y * w + x) * 3;
                rgb[at..at + 3].copy_from_slice(&[230, 230, 230]);
            }
        }
        Picture {
            width: w,
            height: h,
            rgb,
        }
    }

    #[test]
    fn a_tap_on_a_flat_card_selects_the_card() {
        let finder = SectionFinder::new(&card_picture(), 720.0, 400.0);
        let found = finder.find(360.0, 200.0, &[]).expect("the card is found");
        assert!((found.x - 200.0).abs() < 4.0, "{found:?}");
        assert!((found.w - 320.0).abs() < 8.0, "{found:?}");
        assert!((found.h - 200.0).abs() < 8.0, "{found:?}");
    }

    #[test]
    fn the_whole_background_is_too_big() {
        let finder = SectionFinder::new(&card_picture(), 720.0, 400.0);
        assert_eq!(finder.find(20.0, 20.0, &[]), None);
    }
}
