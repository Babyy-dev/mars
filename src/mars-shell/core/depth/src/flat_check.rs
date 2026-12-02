use std::ops::Range;

use crate::depth_map::DepthMap;

const SURFACE_TERMS: usize = 6;
const BOWL_FIT: f64 = 0.9;
const TOP_NEARER_BY: f64 = 0.05;
const SMALLEST_VARIANCE: f64 = 1e-9;
const TOP_SHARE: usize = 10;
const MIDDLE_THIRDS: usize = 3;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Flatness {
    pub r2: f64,
    pub top: f64,
}

impl Flatness {
    #[must_use]
    pub(crate) fn is_flat(self) -> bool {
        self.r2 > BOWL_FIT && self.top > TOP_NEARER_BY
    }
}

fn axis(index: usize, length: usize) -> f64 {
    -1.0 + 2.0 * index as f64 / (length - 1) as f64
}

fn surface_terms(x: f64, y: f64) -> [f64; SURFACE_TERMS] {
    [1.0, x, y, x * x, y * y, x * y]
}

fn solved(
    mut matrix: [[f64; SURFACE_TERMS]; SURFACE_TERMS],
    mut right: [f64; SURFACE_TERMS],
) -> [f64; SURFACE_TERMS] {
    for column in 0..SURFACE_TERMS {
        let pivot = (column..SURFACE_TERMS)
            .max_by(|a, b| {
                matrix[*a][column]
                    .abs()
                    .total_cmp(&matrix[*b][column].abs())
            })
            .expect("a column has at least its own row");
        matrix.swap(column, pivot);
        right.swap(column, pivot);
        let pivot_row = matrix[column];
        for row in column + 1..SURFACE_TERMS {
            let factor = matrix[row][column] / pivot_row[column];
            for (cell, pivot_cell) in matrix[row].iter_mut().zip(pivot_row).skip(column) {
                *cell -= factor * pivot_cell;
            }
            right[row] -= factor * right[column];
        }
    }
    let mut coefficients = [0.0; SURFACE_TERMS];
    for row in (0..SURFACE_TERMS).rev() {
        let known: f64 = (row + 1..SURFACE_TERMS)
            .map(|term| matrix[row][term] * coefficients[term])
            .sum();
        coefficients[row] = (right[row] - known) / matrix[row][row];
    }
    coefficients
}

fn points(map: &DepthMap) -> impl Iterator<Item = ([f64; SURFACE_TERMS], f64)> + '_ {
    map.values.iter().enumerate().map(|(index, value)| {
        let x = axis(index % map.width, map.width);
        let y = axis(index / map.width, map.height);
        (surface_terms(x, y), f64::from(*value))
    })
}

fn bowl_fit(map: &DepthMap) -> f64 {
    let mut normal = [[0.0; SURFACE_TERMS]; SURFACE_TERMS];
    let mut right = [0.0; SURFACE_TERMS];
    for (terms, value) in points(map) {
        for row in 0..SURFACE_TERMS {
            for column in 0..SURFACE_TERMS {
                normal[row][column] += terms[row] * terms[column];
            }
            right[row] += terms[row] * value;
        }
    }
    let coefficients = solved(normal, right);
    let count = map.values.len() as f64;
    let mean = points(map).map(|(_, value)| value).sum::<f64>() / count;
    let mut residual = 0.0;
    let mut variance = 0.0;
    for (terms, value) in points(map) {
        let fitted: f64 = terms.iter().zip(&coefficients).map(|(t, c)| t * c).sum();
        residual += (value - fitted).powi(2);
        variance += (value - mean).powi(2);
    }
    1.0 - (residual / count) / (variance / count).max(SMALLEST_VARIANCE)
}

fn mean_of(map: &DepthMap, rows: Range<usize>, columns: Range<usize>) -> f64 {
    let mut total = 0.0;
    let mut count = 0.0;
    for row in rows {
        for value in &map.values[row * map.width + columns.start..row * map.width + columns.end] {
            total += f64::from(*value);
            count += 1.0;
        }
    }
    total / count
}

fn top_nearness(map: &DepthMap) -> f64 {
    let top_rows = map.height / TOP_SHARE;
    let third_down = map.height / MIDDLE_THIRDS;
    let third_across = map.width / MIDDLE_THIRDS;
    let top = mean_of(map, 0..top_rows, 0..map.width);
    let middle = mean_of(
        map,
        third_down..2 * map.height / MIDDLE_THIRDS,
        third_across..2 * map.width / MIDDLE_THIRDS,
    );
    top - middle
}

#[must_use]
pub(crate) fn flatness(map: &DepthMap) -> Flatness {
    Flatness {
        r2: bowl_fit(map),
        top: top_nearness(map),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(
        clippy::cast_possible_truncation,
        reason = "test depths lie between 0 and 1"
    )]
    fn map_of(width: usize, height: usize, depth: impl Fn(f64, f64) -> f64) -> DepthMap {
        let mut values = Vec::with_capacity(width * height);
        for row in 0..height {
            for column in 0..width {
                values.push(depth(axis(column, width), axis(row, height)) as f32);
            }
        }
        DepthMap {
            width,
            height,
            values,
        }
    }

    #[test]
    fn a_bowl_falling_off_from_the_edges_is_flat() {
        let bowl = map_of(60, 40, |x, y| 0.25 * (x * x + y * y));
        let flatness = flatness(&bowl);
        assert!(flatness.r2 > 0.99);
        assert!(flatness.is_flat());
    }

    #[test]
    fn a_floor_rising_to_the_viewer_is_not_flat() {
        let floor = map_of(60, 40, |_, y| f64::midpoint(y, 1.0));
        assert!(!flatness(&floor).is_flat());
    }

    #[test]
    fn a_subject_in_the_middle_is_not_flat() {
        let subject = map_of(60, 40, |x, y| {
            if x.abs() < 0.3 && y.abs() < 0.3 {
                1.0
            } else {
                0.1
            }
        });
        assert!(!flatness(&subject).is_flat());
    }
}
