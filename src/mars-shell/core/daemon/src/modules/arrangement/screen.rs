use std::path::PathBuf;

use super::density::{self, Distance, Sizes};
use super::geometry::{Point, Rect, Size};
use super::output::{self, Mode, Output};

const SMALLEST_SCALE: f64 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Use {
    Main,
    Extend,
    Mirror,
    Off,
}

impl Use {
    pub(super) const ALL: [Use; 4] = [Use::Main, Use::Extend, Use::Mirror, Use::Off];

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Use::Main => "main",
            Use::Extend => "extend",
            Use::Mirror => "mirror",
            Use::Off => "off",
        }
    }

    #[must_use]
    pub(super) fn arranged(self) -> bool {
        matches!(self, Use::Main | Use::Extend)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rotation {
    Upright,
    Right,
    UpsideDown,
    Left,
}

impl Rotation {
    pub(super) const ALL: [Rotation; 4] = [
        Rotation::Upright,
        Rotation::Right,
        Rotation::UpsideDown,
        Rotation::Left,
    ];

    #[must_use]
    pub(super) fn degrees(self) -> u16 {
        match self {
            Rotation::Upright => 0,
            Rotation::Right => 90,
            Rotation::UpsideDown => 180,
            Rotation::Left => 270,
        }
    }

    #[must_use]
    pub(super) fn transform(self) -> u8 {
        match self {
            Rotation::Upright => 0,
            Rotation::Right => 1,
            Rotation::UpsideDown => 2,
            Rotation::Left => 3,
        }
    }

    #[must_use]
    pub(super) fn from_transform(transform: u8) -> Rotation {
        Rotation::ALL[usize::from(transform % 4)]
    }

    fn sideways(self) -> bool {
        matches!(self, Rotation::Right | Rotation::Left)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Colour {
    Vivid,
    TrueToLife,
}

impl Colour {
    pub(super) const ALL: [Colour; 2] = [Colour::Vivid, Colour::TrueToLife];

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Colour::Vivid => "vivid",
            Colour::TrueToLife => "true",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Depth {
    Eight,
    Ten,
}

impl Depth {
    pub(super) const ALL: [Depth; 2] = [Depth::Eight, Depth::Ten];

    #[must_use]
    pub(super) fn bits(self) -> u8 {
        match self {
            Depth::Eight => 8,
            Depth::Ten => 10,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Workspaces {
    Any,
    FirstFive,
    SecondFive,
}

impl Workspaces {
    pub(super) const ALL: [Workspaces; 3] = [
        Workspaces::Any,
        Workspaces::FirstFive,
        Workspaces::SecondFive,
    ];

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Workspaces::Any => "any",
            Workspaces::FirstFive => "1-5",
            Workspaces::SecondFive => "6-10",
        }
    }

    #[must_use]
    pub(super) fn numbers(self) -> Vec<u8> {
        match self {
            Workspaces::Any => Vec::new(),
            Workspaces::FirstFive => (1..=5).collect(),
            Workspaces::SecondFive => (6..=10).collect(),
        }
    }
}

#[must_use]
pub(super) fn named<T: Copy>(
    all: &[T],
    name: &str,
    name_of: impl Fn(T) -> &'static str,
) -> Option<T> {
    all.iter().copied().find(|value| name_of(*value) == name)
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Screen {
    pub connector: String,
    pub use_as: Use,
    pub at: Point,
    pub scale: f64,
    pub mode: Mode,
    pub rotation: Rotation,
    pub smooth: bool,
    pub colour: Colour,
    pub depth: Depth,
    pub hdr: bool,
    pub profile: Option<PathBuf>,
    pub workspaces: Workspaces,
}

#[must_use]
pub(super) fn distance_of(output: &Output) -> Distance {
    if output.internal() {
        Distance::Internal
    } else {
        Distance::External
    }
}

impl Screen {
    #[must_use]
    pub(super) fn first_seen(output: &Output, use_as: Use) -> Screen {
        let mode = output.preferred_mode().unwrap_or_default();
        Screen {
            connector: output.name.clone(),
            use_as,
            at: Point::default(),
            scale: density::best_scale(mode.resolution, output.physical_width, distance_of(output)),
            mode,
            rotation: Rotation::Upright,
            smooth: output.vrr_capable(),
            colour: Colour::Vivid,
            depth: if output.internal() {
                Depth::Ten
            } else {
                Depth::Eight
            },
            hdr: false,
            profile: None,
            workspaces: Workspaces::Any,
        }
    }

    pub(super) fn fit_to(&mut self, output: &Output) {
        let modes = output.modes();
        let offered = modes.iter().any(|mode| {
            mode.resolution == self.mode.resolution && Mode::same_rate(mode.rate, self.mode.rate)
        });
        if offered || modes.is_empty() {
            return;
        }
        let fallback = output
            .fastest_mode_at(self.mode.resolution)
            .or_else(|| output.preferred_mode());
        if let Some(mode) = fallback {
            self.mode = mode;
        }
        let whole = density::whole_pixel_scales(self.mode.resolution)
            .into_iter()
            .any(|scale| density::same_scale(scale, self.scale));
        if !whole {
            let pixels = self.mode.resolution;
            self.scale = density::best_scale(pixels, output.physical_width, distance_of(output));
        }
    }

    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a mode is a few thousand pixels across, and the scale at least a quarter"
    )]
    pub(super) fn logical_size(&self) -> Size {
        let scale = self.scale.max(SMALLEST_SCALE);
        let width = (f64::from(self.mode.resolution.width) / scale).round() as i32;
        let height = (f64::from(self.mode.resolution.height) / scale).round() as i32;
        if self.rotation.sideways() {
            Size {
                width: height,
                height: width,
            }
        } else {
            Size { width, height }
        }
    }

    #[must_use]
    pub(super) fn internal(&self) -> bool {
        output::is_internal(&self.connector)
    }

    #[must_use]
    pub(super) fn sizes(&self, output: &Output) -> Sizes {
        let pixels = self.mode.resolution;
        let best = density::best_scale(pixels, output.physical_width, distance_of(output));
        density::sizes(pixels, best, self.scale)
    }

    #[must_use]
    pub(super) fn rect(&self) -> Rect {
        Rect {
            at: self.at,
            size: self.logical_size(),
        }
    }
}
