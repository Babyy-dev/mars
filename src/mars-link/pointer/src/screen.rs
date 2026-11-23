use std::ops::RangeInclusive;

use serde::Deserialize;

use crate::display::BadDisplay;
use crate::display::Display;
use crate::display::PointScale;

pub const MM_PER_INCH: f64 = 25.4;
pub const BELIEVABLE_DPI: RangeInclusive<f64> = 50.0..=2_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Bounds {
    fn inside(self, width: u32, height: u32) -> Option<Bounds> {
        let across = i32::try_from(width).unwrap_or(i32::MAX);
        let down = i32::try_from(height).unwrap_or(i32::MAX);
        let clamped = Bounds {
            left: self.left.clamp(0, across),
            top: self.top.clamp(0, down),
            right: self.right.clamp(0, across),
            bottom: self.bottom.clamp(0, down),
        };
        (clamped.right > clamped.left && clamped.bottom > clamped.top).then_some(clamped)
    }

    fn scaled(self, to_logical: impl Fn(u32) -> u32) -> Bounds {
        let side = |px: i32| {
            let logical = to_logical(u32::try_from(px).unwrap_or(0));
            i32::try_from(logical).unwrap_or(i32::MAX)
        };
        Bounds {
            left: side(self.left),
            top: side(self.top),
            right: side(self.right),
            bottom: side(self.bottom),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldLine {
    Vertical,
    Horizontal,
}

impl FoldLine {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            FoldLine::Vertical => "vertical",
            FoldLine::Horizontal => "horizontal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldState {
    Flat,
    HalfOpened,
}

impl FoldState {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            FoldState::Flat => "flat",
            FoldState::HalfOpened => "half_opened",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fold {
    pub line: FoldLine,
    pub bounds: Bounds,
    pub state: FoldState,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "ScreenFields")]
pub struct Screen {
    pub display: Display,
    pub dpi: Option<(f64, f64)>,
    pub corners: Option<[u32; 4]>,
    pub cutouts: Vec<Bounds>,
    pub folds: Vec<Fold>,
}

#[derive(Deserialize)]
struct ScreenFields {
    width: u32,
    height: u32,
    rotation: u32,
    density: u32,
    #[serde(default)]
    xdpi: Option<f64>,
    #[serde(default)]
    ydpi: Option<f64>,
    #[serde(default)]
    corners: Option<[u32; 4]>,
    #[serde(default)]
    cutouts: Option<Vec<Bounds>>,
    #[serde(default)]
    folds: Option<Vec<FoldFields>>,
}

#[derive(Deserialize)]
struct FoldFields {
    #[serde(default)]
    orientation: Option<String>,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    #[serde(default)]
    state: Option<String>,
}

impl TryFrom<ScreenFields> for Screen {
    type Error = BadDisplay;

    fn try_from(fields: ScreenFields) -> Result<Self, BadDisplay> {
        let display = Display::new(fields.width, fields.height, fields.rotation, fields.density)?;
        let (width, height) = (fields.width, fields.height);
        let dpi = fields
            .xdpi
            .zip(fields.ydpi)
            .filter(|(x, y)| BELIEVABLE_DPI.contains(x) && BELIEVABLE_DPI.contains(y));
        let largest_corner = width.min(height) / 2;
        let corners = fields
            .corners
            .map(|corners| corners.map(|radius| radius.min(largest_corner)));
        let cutouts = fields
            .cutouts
            .unwrap_or_default()
            .into_iter()
            .filter_map(|cutout| cutout.inside(width, height))
            .collect();
        let folds = fields
            .folds
            .unwrap_or_default()
            .into_iter()
            .filter_map(|fold| fold_inside(&fold, width, height))
            .collect();
        Ok(Screen {
            display,
            dpi,
            corners,
            cutouts,
            folds,
        })
    }
}

fn fold_inside(fold: &FoldFields, width: u32, height: u32) -> Option<Fold> {
    let raw = Bounds {
        left: fold.left,
        top: fold.top,
        right: fold.right,
        bottom: fold.bottom,
    };
    let across = i32::try_from(width).unwrap_or(i32::MAX);
    let down = i32::try_from(height).unwrap_or(i32::MAX);
    let thin = Bounds {
        right: raw.right.max(raw.left.saturating_add(1)).min(across),
        bottom: raw.bottom.max(raw.top.saturating_add(1)).min(down),
        ..raw
    };
    let bounds = thin.inside(width, height)?;
    let named = |word: &Option<String>| word.as_deref().map(str::to_ascii_lowercase);
    let line = match named(&fold.orientation).as_deref() {
        Some("vertical") => FoldLine::Vertical,
        Some("horizontal") => FoldLine::Horizontal,
        _ if bounds.bottom - bounds.top >= bounds.right - bounds.left => FoldLine::Vertical,
        _ => FoldLine::Horizontal,
    };
    let state = match named(&fold.state).as_deref() {
        Some("half_opened" | "half-opened" | "halfopened") => FoldState::HalfOpened,
        _ => FoldState::Flat,
    };
    Some(Fold {
        line,
        bounds,
        state,
    })
}

impl Screen {
    #[must_use]
    pub fn size_mm(&self) -> Option<(f64, f64)> {
        let (xdpi, ydpi) = self.dpi?;
        Some((
            self.display.width_px() / xdpi * MM_PER_INCH,
            self.display.height_px() / ydpi * MM_PER_INCH,
        ))
    }

    #[must_use]
    pub fn corners_in(&self, scale: PointScale) -> Option<[u32; 4]> {
        self.corners
            .map(|corners| corners.map(|radius| scale.points(radius)))
    }

    #[must_use]
    pub fn cutouts_in(&self, scale: PointScale) -> Vec<Bounds> {
        self.cutouts
            .iter()
            .map(|cutout| cutout.scaled(|px| scale.points(px)))
            .collect()
    }

    #[must_use]
    pub fn folds_in(&self, scale: PointScale) -> Vec<Fold> {
        self.folds
            .iter()
            .map(|fold| Fold {
                bounds: fold.bounds.scaled(|px| scale.points(px)),
                ..*fold
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::Units;

    fn android(screen: &Screen) -> PointScale {
        screen.display.scale(Units::Android)
    }

    fn read(body: serde_json::Value) -> Result<Screen, serde_json::Error> {
        serde_json::from_value(body)
    }

    #[test]
    fn the_bare_four_fields_are_enough() {
        let screen =
            read(serde_json::json!({"width": 2800, "height": 1752, "rotation": 0, "density": 320}))
                .expect("valid");
        assert_eq!(screen.display.logical_size(), (1400, 876));
        assert_eq!(screen.size_mm(), None);
        assert_eq!(screen.corners_in(android(&screen)), None);
        assert!(screen.cutouts.is_empty() && screen.folds.is_empty());
    }

    #[test]
    fn nulls_count_as_unknown_and_bad_display_values_refuse_the_packet() {
        let nulls = serde_json::json!({"width": 1080, "height": 2340, "rotation": 0, "density": 450,
            "xdpi": null, "ydpi": null, "corners": null, "cutouts": null, "folds": null});
        assert!(read(nulls).is_ok());
        let tilted =
            serde_json::json!({"width": 1080, "height": 2340, "rotation": 45, "density": 450});
        assert!(read(tilted).is_err());
        let missing = serde_json::json!({"width": 1080, "height": 2340, "rotation": 0});
        assert!(read(missing).is_err());
    }

    #[test]
    fn a_phone_with_a_hole_and_round_corners_comes_out_in_logical_px_and_mm() {
        let screen = read(serde_json::json!({
            "width": 1080, "height": 2340, "rotation": 0, "density": 480,
            "xdpi": 409.4, "ydpi": 410.1,
            "corners": [120, 120, 120, 9000],
            "cutouts": [{"left": 510, "top": 30, "right": 570, "bottom": 90},
                        {"left": 2000, "top": 0, "right": 2100, "bottom": 50}],
        }))
        .expect("valid");
        let (width_mm, height_mm) = screen.size_mm().expect("dpi given");
        assert!((width_mm - 67.0).abs() < 0.1, "{width_mm}");
        assert!((height_mm - 144.9).abs() < 0.1, "{height_mm}");
        assert_eq!(screen.corners_in(android(&screen)), Some([40, 40, 40, 180]));
        assert_eq!(
            screen.cutouts_in(android(&screen)),
            vec![Bounds {
                left: 170,
                top: 10,
                right: 190,
                bottom: 30
            }]
        );
    }

    #[test]
    fn an_unbelievable_dpi_is_unknown() {
        let screen = read(
            serde_json::json!({"width": 1080, "height": 2340, "rotation": 0,
            "density": 480, "xdpi": 1.0, "ydpi": 410.0}),
        )
        .expect("valid");
        assert_eq!(screen.dpi, None);
    }

    #[test]
    fn a_fold_keeps_its_line_and_state_and_a_zero_width_hinge_still_draws() {
        let screen = read(serde_json::json!({
            "width": 2176, "height": 1812, "rotation": 0, "density": 420,
            "folds": [{"orientation": "VERTICAL", "left": 1088, "top": 0, "right": 1088,
                       "bottom": 1812, "state": "HALF_OPENED"},
                      {"left": 0, "top": 900, "right": 2176, "bottom": 900}],
        }))
        .expect("valid");
        assert_eq!(screen.folds.len(), 2);
        assert_eq!(screen.folds[0].line, FoldLine::Vertical);
        assert_eq!(screen.folds[0].state, FoldState::HalfOpened);
        assert_eq!(screen.folds[0].bounds.right, 1089);
        assert_eq!(screen.folds[1].line, FoldLine::Horizontal);
        assert_eq!(screen.folds[1].state, FoldState::Flat);
        assert_eq!(screen.folds_in(android(&screen))[0].bounds.left, 414);
    }
}
