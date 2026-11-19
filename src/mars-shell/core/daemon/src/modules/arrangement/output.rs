use std::fmt;
use std::str::FromStr;

use serde::Deserialize;
use serde_json::Value;

use super::geometry::Point;

const INTERNAL_CONNECTORS: [&str; 3] = ["eDP", "LVDS", "DSI"];
const SAME_RATE: f64 = 0.01;
const SHOWN_RATE: f64 = 0.05;
const NOT_MIRRORING: &str = "none";
const TEN_BIT_FORMAT: &str = "2101010";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl fmt::Display for Resolution {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}x{}", self.width, self.height)
    }
}

impl FromStr for Resolution {
    type Err = ();

    fn from_str(text: &str) -> Result<Resolution, ()> {
        let (width, height) = text.split_once('x').ok_or(())?;
        Ok(Resolution {
            width: width.trim().parse().map_err(|_| ())?,
            height: height.trim().parse().map_err(|_| ())?,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Mode {
    pub resolution: Resolution,
    pub rate: f64,
}

impl Mode {
    #[must_use]
    pub(super) fn same_rate(a: f64, b: f64) -> bool {
        (a - b).abs() < SAME_RATE
    }

    #[must_use]
    pub(super) fn shown_as(&self, live: &Mode) -> bool {
        self.resolution == live.resolution && (self.rate - live.rate).abs() < SHOWN_RATE
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}@{:.2}", self.resolution, self.rate)
    }
}

impl FromStr for Mode {
    type Err = ();

    fn from_str(text: &str) -> Result<Mode, ()> {
        let (resolution, rate) = text.split_once('@').ok_or(())?;
        let rate: f64 = rate.trim().trim_end_matches("Hz").parse().map_err(|_| ())?;
        if !rate.is_finite() || rate <= 0.0 {
            return Err(());
        }
        Ok(Mode {
            resolution: resolution.parse()?,
            rate,
        })
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct HardwareDetails {
    hdr: bool,
    #[serde(rename = "vrrCapable")]
    vrr_capable: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct Output {
    id: i64,
    pub name: String,
    pub make: String,
    pub model: String,
    pub serial: String,
    width: u32,
    height: u32,
    #[serde(rename = "refreshRate")]
    refresh_rate: f64,
    #[serde(rename = "physicalWidth")]
    pub physical_width: u32,
    #[serde(rename = "physicalHeight")]
    pub physical_height: u32,
    #[serde(rename = "availableModes")]
    available_modes: Vec<String>,
    #[serde(rename = "hardwareDetails")]
    hardware_details: HardwareDetails,
    x: i32,
    y: i32,
    scale: f64,
    transform: u8,
    pub disabled: bool,
    #[serde(rename = "mirrorOf")]
    mirror_of: String,
    #[serde(rename = "currentFormat")]
    current_format: String,
    #[serde(rename = "colorManagementPreset")]
    colour_preset: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Live {
    pub mode: Mode,
    pub at: Point,
    pub scale: f64,
    pub transform: u8,
    pub mirror_of: Option<String>,
    pub ten_bit: bool,
    pub colour_preset: String,
}

#[must_use]
pub(super) fn outputs_in(answer: &Value) -> Vec<Output> {
    answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|output| Output::deserialize(output).ok())
        .filter(|output| !output.name.is_empty())
        .collect()
}

#[must_use]
pub(super) fn is_internal(connector: &str) -> bool {
    INTERNAL_CONNECTORS
        .iter()
        .any(|start| connector.starts_with(start))
}

impl Output {
    #[must_use]
    pub(super) fn internal(&self) -> bool {
        is_internal(&self.name)
    }

    #[must_use]
    pub(super) fn live(&self, all: &[Output]) -> Option<Live> {
        if self.disabled {
            return None;
        }
        let mirror_of = match self.mirror_of.as_str() {
            "" | NOT_MIRRORING => None,
            mirrored => Some(
                mirrored
                    .parse::<i64>()
                    .ok()
                    .and_then(|id| all.iter().find(|output| output.id == id))
                    .map_or_else(|| mirrored.to_string(), |output| output.name.clone()),
            ),
        };
        Some(Live {
            mode: Mode {
                resolution: Resolution {
                    width: self.width,
                    height: self.height,
                },
                rate: self.refresh_rate,
            },
            at: Point {
                x: self.x,
                y: self.y,
            },
            scale: self.scale,
            transform: self.transform,
            mirror_of,
            ten_bit: self.current_format.contains(TEN_BIT_FORMAT),
            colour_preset: self.colour_preset.clone(),
        })
    }

    #[must_use]
    pub(super) fn hdr_capable(&self) -> bool {
        self.hardware_details.hdr
    }

    #[must_use]
    pub(super) fn vrr_capable(&self) -> bool {
        self.hardware_details.vrr_capable
    }

    #[must_use]
    pub(super) fn modes(&self) -> Vec<Mode> {
        let listed: Vec<Mode> = self
            .available_modes
            .iter()
            .filter_map(|mode| mode.parse().ok())
            .collect();
        if !listed.is_empty() || self.width == 0 || self.height == 0 {
            return listed;
        }
        vec![Mode {
            resolution: Resolution {
                width: self.width,
                height: self.height,
            },
            rate: self.refresh_rate,
        }]
    }

    #[must_use]
    pub(super) fn resolutions(&self) -> Vec<Resolution> {
        let mut distinct: Vec<Resolution> = Vec::new();
        for mode in self.modes() {
            if !distinct.contains(&mode.resolution) {
                distinct.push(mode.resolution);
            }
        }
        distinct
    }

    #[must_use]
    pub(super) fn rates_at(&self, resolution: Resolution) -> Vec<f64> {
        let mut rates: Vec<f64> = Vec::new();
        for mode in self.modes() {
            if mode.resolution == resolution
                && !rates.iter().any(|rate| Mode::same_rate(*rate, mode.rate))
            {
                rates.push(mode.rate);
            }
        }
        rates.sort_by(|a, b| b.total_cmp(a));
        rates
    }

    #[must_use]
    pub(super) fn fastest_mode_at(&self, resolution: Resolution) -> Option<Mode> {
        let rate = self.rates_at(resolution).first().copied()?;
        Some(Mode { resolution, rate })
    }

    #[must_use]
    pub(super) fn preferred_mode(&self) -> Option<Mode> {
        let preferred = self.resolutions().first().copied()?;
        self.fastest_mode_at(preferred)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn modes_read_as_hyprland_lists_them() {
        let mode: Mode = "2880x1800@120.00Hz".parse().unwrap();
        assert_eq!(
            mode.resolution,
            Resolution {
                width: 2880,
                height: 1800
            }
        );
        assert!(Mode::same_rate(mode.rate, 120.0));
        assert_eq!(mode.to_string(), "2880x1800@120.00");
        assert_eq!(
            "3840x2160@60.0".parse::<Mode>().unwrap().to_string(),
            "3840x2160@60.00"
        );
        for wrong in ["preferred", "2880x1800", "axb@60", "1x1@0"] {
            assert!(wrong.parse::<Mode>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn resolutions_keep_the_preferred_first_and_rates_go_highest_first() {
        let output = Output::deserialize(&json!({
            "name": "DP-1",
            "availableModes": ["3840x2160@60.00Hz", "3840x2160@30.00Hz", "2560x1440@59.95Hz",
                               "3840x2160@59.94Hz", "2560x1440@75.00Hz"]
        }))
        .unwrap();
        let four_k = Resolution {
            width: 3840,
            height: 2160,
        };
        assert_eq!(output.resolutions()[0], four_k);
        assert_eq!(output.resolutions().len(), 2);
        assert_eq!(output.rates_at(four_k), [60.0, 59.94, 30.0]);
        assert_eq!(
            output.preferred_mode().unwrap().to_string(),
            "3840x2160@60.00"
        );
    }

    #[test]
    fn a_screen_without_listed_modes_offers_the_one_it_shows() {
        let output = Output::deserialize(
            &json!({"name": "HDMI-A-1", "width": 1920, "height": 1080, "refreshRate": 60.0}),
        )
        .unwrap();
        assert_eq!(
            output.preferred_mode().unwrap().to_string(),
            "1920x1080@60.00"
        );
    }
}
