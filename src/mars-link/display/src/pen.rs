use serde::Deserialize;

pub const PRESSURE_STEPS: i32 = 4095;
const CONTACT_FLOOR: i32 = 205;
const STYLUS_PRIMARY: u32 = 0x20;
const STYLUS_SECONDARY: u32 = 0x40;
pub const TILT_DEGREES: i32 = 90;
const FLATTEST_DEGREES: f64 = 89.0;
const DEVICE_PREFIX: &str = "mars-link pen ";

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
pub struct PenSample {
    #[serde(default)]
    pub near: bool,
    #[serde(default)]
    pub touching: bool,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub pressure: f64,
    #[serde(default)]
    pub tilt: f64,
    #[serde(default)]
    pub orientation: f64,
    #[serde(default)]
    pub eraser: bool,
    #[serde(default)]
    pub buttons: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenTool {
    Pen,
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenButton {
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PenAct {
    At {
        x: f64,
        y: f64,
        pressure: i32,
        tilt_x: i32,
        tilt_y: i32,
    },
    Pressure(i32),
    Tool(PenTool, bool),
    Touch(bool),
    Button(PenButton, bool),
    Report,
}

#[derive(Debug, Default)]
pub struct Pen {
    tool: Option<PenTool>,
    touching: bool,
    buttons: u32,
}

impl Pen {
    pub fn act(&mut self, sample: &PenSample) -> Vec<PenAct> {
        let tool = sample.near.then_some(if sample.eraser {
            PenTool::Eraser
        } else {
            PenTool::Pen
        });
        let mut acts = if self.tool.is_some() && self.tool != tool {
            self.leave()
        } else {
            Vec::new()
        };
        let Some(tool) = tool else {
            return acts;
        };
        if self.tool.is_none() {
            self.tool = Some(tool);
            acts.push(at(&PenSample {
                touching: false,
                ..*sample
            }));
            acts.push(PenAct::Tool(tool, true));
            acts.push(PenAct::Report);
        }
        acts.push(at(sample));
        if sample.touching != self.touching {
            self.touching = sample.touching;
            acts.push(PenAct::Touch(sample.touching));
        }
        self.press(sample.buttons, &mut acts);
        acts.push(PenAct::Report);
        acts
    }

    pub fn leave(&mut self) -> Vec<PenAct> {
        let mut acts = Vec::new();
        let Some(tool) = self.tool.take() else {
            return acts;
        };
        if self.touching {
            self.touching = false;
            acts.push(PenAct::Pressure(0));
            acts.push(PenAct::Touch(false));
        }
        self.press(0, &mut acts);
        acts.push(PenAct::Tool(tool, false));
        acts.push(PenAct::Report);
        acts
    }

    fn press(&mut self, buttons: u32, acts: &mut Vec<PenAct>) {
        for (mask, button) in [
            (STYLUS_PRIMARY, PenButton::Primary),
            (STYLUS_SECONDARY, PenButton::Secondary),
        ] {
            let down = buttons & mask != 0;
            if down != (self.buttons & mask != 0) {
                acts.push(PenAct::Button(button, down));
            }
        }
        self.buttons = buttons & (STYLUS_PRIMARY | STYLUS_SECONDARY);
    }
}

fn at(sample: &PenSample) -> PenAct {
    let (tilt_x, tilt_y) = tilts(sample.tilt, sample.orientation);
    PenAct::At {
        x: sample.x.clamp(0.0, 1.0),
        y: sample.y.clamp(0.0, 1.0),
        pressure: pressure(sample.touching, sample.pressure),
        tilt_x,
        tilt_y,
    }
}

fn pressure(touching: bool, pressure: f64) -> i32 {
    if !touching {
        return 0;
    }
    let pressure = if pressure.is_finite() { pressure } else { 0.0 };
    let span = f64::from(PRESSURE_STEPS - CONTACT_FLOOR);
    whole(
        f64::from(CONTACT_FLOOR) + pressure.clamp(0.0, 1.0) * span,
        CONTACT_FLOOR,
        PRESSURE_STEPS,
    )
}

#[must_use]
pub fn tilts(tilt: f64, orientation: f64) -> (i32, i32) {
    if !tilt.is_finite() || !orientation.is_finite() {
        return (0, 0);
    }
    let lean = tilt.clamp(0.0, FLATTEST_DEGREES.to_radians()).tan();
    let across = (-orientation.sin() * lean).atan();
    let down = (orientation.cos() * lean).atan();
    (degrees(across), degrees(down))
}

fn degrees(radians: f64) -> i32 {
    whole(radians.to_degrees(), -TILT_DEGREES, TILT_DEGREES)
}

pub(crate) fn whole(value: f64, low: i32, high: i32) -> i32 {
    let rounded = value.round().clamp(f64::from(low), f64::from(high));
    #[expect(clippy::cast_possible_truncation, reason = "clamped to an i32 range")]
    let whole = rounded as i32;
    whole
}

#[must_use]
pub fn device_name(output: &str) -> String {
    format!("{DEVICE_PREFIX}{output}")
}

#[must_use]
pub fn hyprland_device_name(output: &str) -> String {
    device_name(output).to_lowercase().replace(' ', "-")
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;
    use std::f64::consts::FRAC_PI_4;
    use std::f64::consts::PI;

    use super::*;

    fn hovering(x: f64) -> PenSample {
        PenSample {
            near: true,
            x,
            y: 0.5,
            ..PenSample::default()
        }
    }

    fn pressing(pressure: f64) -> PenSample {
        PenSample {
            touching: true,
            pressure,
            ..hovering(0.5)
        }
    }

    fn tools(acts: &[PenAct]) -> Vec<(PenTool, bool)> {
        acts.iter()
            .filter_map(|act| match act {
                PenAct::Tool(tool, on) => Some((*tool, *on)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_pen_that_lands_without_hovering_comes_near_before_it_presses() {
        let mut pen = Pen::default();
        let acts = pen.act(&pressing(0.6));
        let near = acts
            .iter()
            .position(|act| *act == PenAct::Tool(PenTool::Pen, true));
        let first_report = acts.iter().position(|act| *act == PenAct::Report);
        let touch = acts.iter().position(|act| *act == PenAct::Touch(true));
        assert!(near < first_report && first_report < touch);
        assert!(matches!(acts[0], PenAct::At { pressure: 0, .. }));
    }

    #[test]
    fn leaving_keeps_the_tilt_and_drops_the_pressure() {
        let mut pen = Pen::default();
        pen.act(&pressing(0.5));
        let gone = pen.leave();
        assert!(gone.contains(&PenAct::Pressure(0)));
        assert!(!gone.iter().any(|act| matches!(act, PenAct::At { .. })));
    }

    #[test]
    fn a_hover_brings_the_pen_near_once() {
        let mut pen = Pen::default();
        assert_eq!(tools(&pen.act(&hovering(0.1))), [(PenTool::Pen, true)]);
        assert_eq!(tools(&pen.act(&hovering(0.2))), []);
    }

    #[test]
    fn touching_presses_and_lifting_lets_go_without_leaving() {
        let mut pen = Pen::default();
        pen.act(&hovering(0.5));
        assert!(pen.act(&pressing(0.4)).contains(&PenAct::Touch(true)));
        let lifted = pen.act(&hovering(0.5));
        assert!(lifted.contains(&PenAct::Touch(false)));
        assert_eq!(tools(&lifted), []);
    }

    #[test]
    fn the_lightest_touch_is_at_libinputs_tip_threshold() {
        let tip = f64::from(PRESSURE_STEPS) * 0.05;
        assert_eq!(pressure(false, 0.7), 0);
        assert!(f64::from(pressure(true, 0.0)) >= tip);
        assert_eq!(pressure(true, f64::NAN), CONTACT_FLOOR);
        assert_eq!(pressure(true, 1.0), PRESSURE_STEPS);
        assert_eq!(pressure(true, 3.0), PRESSURE_STEPS);
        assert!(pressure(true, 0.5) > pressure(true, 0.2));
    }

    #[test]
    fn going_away_while_pressed_lifts_first() {
        let mut pen = Pen::default();
        pen.act(&PenSample {
            buttons: STYLUS_PRIMARY,
            ..pressing(0.5)
        });
        let gone = pen.act(&PenSample::default());
        let touch = gone.iter().position(|act| *act == PenAct::Touch(false));
        let button = gone
            .iter()
            .position(|act| *act == PenAct::Button(PenButton::Primary, false));
        let out = gone
            .iter()
            .position(|act| *act == PenAct::Tool(PenTool::Pen, false));
        assert!(touch < out && button < out && out.is_some());
        assert!(pen.act(&PenSample::default()).is_empty());
    }

    #[test]
    fn turning_to_the_eraser_leaves_then_comes_near_in_its_own_reports() {
        let mut pen = Pen::default();
        pen.act(&hovering(0.5));
        let swapped = pen.act(&PenSample {
            eraser: true,
            ..hovering(0.5)
        });
        assert_eq!(
            tools(&swapped),
            [(PenTool::Pen, false), (PenTool::Eraser, true)]
        );
        let reports = swapped.iter().filter(|act| **act == PenAct::Report).count();
        assert_eq!(reports, 3);
    }

    #[test]
    fn side_buttons_follow_android_masks() {
        let mut pen = Pen::default();
        let pressed = pen.act(&PenSample {
            buttons: STYLUS_PRIMARY | STYLUS_SECONDARY,
            ..hovering(0.5)
        });
        assert!(pressed.contains(&PenAct::Button(PenButton::Primary, true)));
        assert!(pressed.contains(&PenAct::Button(PenButton::Secondary, true)));
        let held = pen.act(&PenSample {
            buttons: STYLUS_PRIMARY | STYLUS_SECONDARY,
            ..hovering(0.5)
        });
        assert!(!held.iter().any(|act| matches!(act, PenAct::Button(..))));
    }

    #[test]
    fn an_upright_pen_has_no_tilt() {
        assert_eq!(tilts(0.0, 1.0), (0, 0));
    }

    #[test]
    fn the_top_leans_away_from_where_the_tip_points() {
        assert_eq!(tilts(FRAC_PI_4, 0.0), (0, 45));
        assert_eq!(tilts(FRAC_PI_4, FRAC_PI_2), (-45, 0));
        assert_eq!(tilts(FRAC_PI_4, -FRAC_PI_2), (45, 0));
        assert_eq!(tilts(FRAC_PI_4, PI), (0, -45));
    }

    #[test]
    fn a_lean_toward_a_corner_shares_it_between_the_axes() {
        let (across, down) = tilts(FRAC_PI_4, -FRAC_PI_4);
        assert_eq!((across, down), (35, 35));
    }

    #[test]
    fn a_flat_pen_tops_out_just_short_of_ninety() {
        assert_eq!(tilts(FRAC_PI_2, FRAC_PI_2), (-89, 0));
        assert_eq!(tilts(FRAC_PI_2, 0.0), (0, 89));
        assert_eq!(tilts(f64::NAN, 0.0), (0, 0));
    }

    #[test]
    fn hyprland_names_the_device_in_lower_case_with_dashes() {
        assert_eq!(
            hyprland_device_name("MARSLINK-AB12CD34"),
            "mars-link-pen-marslink-ab12cd34"
        );
    }
}
