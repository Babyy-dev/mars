use std::cmp::Reverse;
use std::collections::HashMap;

use super::rgb_image::Rgb;

const LUMINANCE_WEIGHTS: [i32; 3] = [77, 150, 29];

fn pixel_hash(pixel: Rgb) -> u32 {
    let [r, g, b] = pixel.map(u32::from);
    r.wrapping_mul(463) ^ (g << 8).wrapping_mul(10069) ^ (b << 16).wrapping_mul(64997)
}

fn distance(a: Rgb, b: Rgb) -> u32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| u32::from(x.abs_diff(y)).pow(2))
        .sum()
}

struct Colour {
    pixel: Rgb,
    count: u32,
}

struct Colours {
    list: Vec<Colour>,
    by_hash: HashMap<u32, usize>,
}

impl Colours {
    fn of(pixels: &[Rgb]) -> Colours {
        let mut colours = Colours {
            list: Vec::new(),
            by_hash: HashMap::new(),
        };
        for &pixel in pixels {
            let next = colours.list.len();
            let at = *colours.by_hash.entry(pixel_hash(pixel)).or_insert(next);
            if at == next {
                colours.list.push(Colour { pixel, count: 0 });
            }
            colours.list[at].count += 1;
        }
        colours
    }

    fn of_pixel(&self, pixel: Rgb) -> usize {
        self.by_hash[&pixel_hash(pixel)]
    }
}

struct Cell {
    colours: Vec<usize>,
    pixel_count: u32,
    halves: Option<(usize, usize)>,
}

struct Tree<'a> {
    colours: &'a Colours,
    cells: Vec<Cell>,
}

impl Tree<'_> {
    fn range(&self, cell: usize, axis: usize) -> (u8, u8) {
        let values = self.cells[cell]
            .colours
            .iter()
            .map(|&c| self.colours.list[c].pixel[axis]);
        let low = values.clone().min().unwrap_or(0);
        let high = values.max().unwrap_or(0);
        (low, high)
    }

    fn volume(&self, cell: usize) -> i32 {
        (0..3)
            .map(|axis| {
                let (low, high) = self.range(cell, axis);
                i32::from(high) - i32::from(low) + 1
            })
            .product()
    }

    fn widest_axis(&self, cell: usize) -> usize {
        let mut best = 0;
        let mut axis = 0;
        for (candidate, weight) in LUMINANCE_WEIGHTS.iter().enumerate() {
            let (low, high) = self.range(cell, candidate);
            let spread = (i32::from(high) - i32::from(low)) * weight;
            if candidate == 0 || best < spread {
                best = spread;
                axis = candidate;
            }
        }
        axis
    }

    fn split(&mut self, cell: usize) -> (usize, usize) {
        let axis = self.widest_axis(cell);
        let value = |c: &usize| self.colours.list[*c].pixel[axis];
        let count = |c: &usize| self.colours.list[*c].count;
        let total = self.cells[cell].pixel_count;
        let mut sorted = self.cells[cell].colours.clone();
        sorted.sort_by_key(|c| Reverse(value(c)));
        let mut left_count = 0;
        let mut cut = 0;
        while cut < sorted.len() {
            left_count += count(&sorted[cut]);
            cut += 1;
            if left_count * 2 > total {
                break;
            }
        }
        if cut < sorted.len() {
            let split_value = value(&sorted[cut - 1]);
            while cut < sorted.len() && value(&sorted[cut]) == split_value {
                left_count += count(&sorted[cut]);
                cut += 1;
            }
        }
        if cut == sorted.len() {
            let tail_value = value(&sorted[sorted.len() - 1]);
            while cut > 0 && value(&sorted[cut - 1]) == tail_value {
                cut -= 1;
                left_count -= count(&sorted[cut]);
            }
        }
        let right = sorted.split_off(cut);
        let left_cell = self.cells.len();
        self.cells.push(Cell {
            colours: sorted,
            pixel_count: left_count,
            halves: None,
        });
        self.cells.push(Cell {
            colours: right,
            pixel_count: total - left_count,
            halves: None,
        });
        self.cells[cell].halves = Some((left_cell, left_cell + 1));
        (left_cell, left_cell + 1)
    }

    fn numbered_leaves(&self, cell: usize, palette_of: &mut [usize], next: &mut usize) {
        if let Some((left, right)) = self.cells[cell].halves {
            self.numbered_leaves(left, palette_of, next);
            self.numbered_leaves(right, palette_of, next);
            return;
        }
        for &colour in &self.cells[cell].colours {
            palette_of[colour] = *next;
        }
        if !self.cells[cell].colours.is_empty() {
            *next += 1;
        }
    }
}

struct Heap {
    slots: Vec<usize>,
}

impl Heap {
    fn order(cells: &[Cell], a: usize, b: usize) -> i64 {
        i64::from(cells[a].pixel_count) - i64::from(cells[b].pixel_count)
    }

    fn push(&mut self, cells: &[Cell], cell: usize) {
        self.slots.push(cell);
        let mut at = self.slots.len() - 1;
        while at != 1 && Heap::order(cells, cell, self.slots[at / 2]) > 0 {
            self.slots[at] = self.slots[at / 2];
            at /= 2;
        }
        self.slots[at] = cell;
    }

    fn pop(&mut self, cells: &[Cell]) -> Option<usize> {
        let count = self.slots.len() - 1;
        if count == 0 {
            return None;
        }
        let top = self.slots[1];
        let last = self.slots.pop().expect("counted above");
        let count = count - 1;
        if count == 0 {
            return Some(top);
        }
        let mut at = 1;
        while at * 2 <= count {
            let mut child = at * 2;
            if child < count && Heap::order(cells, self.slots[child], self.slots[child + 1]) < 0 {
                child += 1;
            }
            if Heap::order(cells, last, self.slots[child]) > 0 {
                break;
            }
            self.slots[at] = self.slots[child];
            at = child;
        }
        self.slots[at] = last;
        Some(top)
    }
}

fn cut_tree(colours: &Colours, pixel_count: u32, wanted: usize) -> Tree<'_> {
    let mut tree = Tree {
        colours,
        cells: vec![Cell {
            colours: (0..colours.list.len()).collect(),
            pixel_count,
            halves: None,
        }],
    };
    let mut heap = Heap { slots: vec![0] };
    heap.push(&tree.cells, 0);
    'cutting: for _ in 1..wanted {
        let cell = loop {
            let Some(cell) = heap.pop(&tree.cells) else {
                break 'cutting;
            };
            if tree.volume(cell) != 1 {
                break cell;
            }
        };
        let (left, right) = tree.split(cell);
        heap.push(&tree.cells, left);
        heap.push(&tree.cells, right);
    }
    tree
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "C's (int)(0.5 + mean) of a mean of bytes"
)]
fn mean_byte(sum: u64, count: u64) -> u8 {
    (0.5 + sum as f64 / count as f64) as u8
}

fn averages(pixels: &[Rgb], cell_of_pixel: impl Fn(Rgb) -> usize, cells: usize) -> Vec<Rgb> {
    let mut sums = vec![[0_u64; 3]; cells];
    let mut counts = vec![0_u64; cells];
    for &pixel in pixels {
        let cell = cell_of_pixel(pixel);
        for (sum, channel) in sums[cell].iter_mut().zip(pixel) {
            *sum += u64::from(channel);
        }
        counts[cell] += 1;
    }
    sums.iter()
        .zip(&counts)
        .map(|(sum, &count)| sum.map(|s| mean_byte(s, count)))
        .collect()
}

struct Nearness {
    between: Vec<Vec<u32>>,
    by_nearness: Vec<Vec<usize>>,
}

impl Nearness {
    fn of(palette: &[Rgb]) -> Nearness {
        let between: Vec<Vec<u32>> = palette
            .iter()
            .map(|&a| palette.iter().map(|&b| distance(a, b)).collect())
            .collect();
        let by_nearness = between
            .iter()
            .map(|row| {
                let mut order: Vec<usize> = (0..row.len()).collect();
                order.sort_by_key(|&j| (row[j], j));
                order
            })
            .collect();
        Nearness {
            between,
            by_nearness,
        }
    }

    fn nearest(&self, palette: &[Rgb], own: usize, pixel: Rgb) -> usize {
        let mut best = own;
        let mut best_distance = distance(palette[own], pixel);
        let reach = best_distance << 2;
        for &candidate in &self.by_nearness[own] {
            if self.between[own][candidate] > reach {
                break;
            }
            let candidate_distance = distance(palette[candidate], pixel);
            if candidate_distance < best_distance {
                best_distance = candidate_distance;
                best = candidate;
            }
        }
        best
    }
}

pub(super) struct PaletteColour {
    pub count: u32,
    pub colour: Rgb,
}

#[must_use]
pub(super) fn quantized(pixels: &[Rgb], wanted: usize) -> Vec<PaletteColour> {
    let colours = Colours::of(pixels);
    let pixel_count = u32::try_from(pixels.len()).expect("a thumbnail's pixels fit u32");
    let tree = cut_tree(&colours, pixel_count, wanted);
    let mut palette_of = vec![0; colours.list.len()];
    let mut entries = 0;
    tree.numbered_leaves(0, &mut palette_of, &mut entries);
    let entry_of = |pixel: Rgb| palette_of[colours.of_pixel(pixel)];
    let palette = averages(pixels, entry_of, entries);
    let nearness = Nearness::of(&palette);
    let mut counts = vec![0_u32; entries];
    let mut mapped: HashMap<Rgb, usize> = HashMap::new();
    for &pixel in pixels {
        let entry = *mapped
            .entry(pixel)
            .or_insert_with(|| nearness.nearest(&palette, entry_of(pixel), pixel));
        counts[entry] += 1;
    }
    counts
        .into_iter()
        .zip(palette)
        .filter(|(count, _)| *count > 0)
        .map(|(count, colour)| PaletteColour { count, colour })
        .collect()
}
