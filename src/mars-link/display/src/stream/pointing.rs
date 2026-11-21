use wayland_client::protocol::wl_pointer::Axis;
use wayland_client::protocol::wl_pointer::AxisSource;
use wayland_client::protocol::wl_pointer::ButtonState;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use crate::touch::Act;
use crate::touch::Button;

const BUTTON_LEFT: u32 = 0x110;
const BUTTON_RIGHT: u32 = 0x111;
const BUTTON_MIDDLE: u32 = 0x112;
const PX_PER_WHEEL_STEP: f64 = 15.0;

pub(crate) struct Pointing {
    pub(crate) pointer: ZwlrVirtualPointerV1,
    pub(crate) extent: (u32, u32),
    pub(crate) logical: (u32, u32),
}

impl Pointing {
    pub(crate) fn play(&self, acts: &[Act], time_ms: u32) {
        if acts.is_empty() {
            return;
        }
        for act in acts {
            self.play_one(*act, time_ms);
        }
        self.pointer.frame();
    }

    fn play_one(&self, act: Act, time: u32) {
        let (width, height) = self.extent;
        match act {
            Act::Move(spot) => self.pointer.motion_absolute(
                time,
                share(spot.x, width),
                share(spot.y, height),
                width,
                height,
            ),
            Act::Press(button) => self
                .pointer
                .button(time, code(button), ButtonState::Pressed),
            Act::Release(button) => {
                self.pointer
                    .button(time, code(button), ButtonState::Released);
            }
            Act::Scroll { dx, dy } => {
                let (across, down) = self.logical;
                self.pointer.axis_source(AxisSource::Finger);
                self.axis(time, Axis::HorizontalScroll, dx * f64::from(across));
                self.axis(time, Axis::VerticalScroll, dy * f64::from(down));
            }
            Act::Wheel { dx, dy } => {
                self.pointer.axis_source(AxisSource::Wheel);
                for (axis, steps) in [(Axis::HorizontalScroll, dx), (Axis::VerticalScroll, dy)] {
                    if steps != 0.0 {
                        self.pointer.axis_discrete(
                            time,
                            axis,
                            steps * PX_PER_WHEEL_STEP,
                            whole_steps(steps),
                        );
                    }
                }
            }
        }
    }

    fn axis(&self, time: u32, axis: Axis, value: f64) {
        if value != 0.0 {
            self.pointer.axis(time, axis, value);
        }
    }
}

fn code(button: Button) -> u32 {
    match button {
        Button::Left => BUTTON_LEFT,
        Button::Right => BUTTON_RIGHT,
        Button::Middle => BUTTON_MIDDLE,
    }
}

fn share(fraction: f64, extent: u32) -> u32 {
    let scaled = (fraction.clamp(0.0, 1.0) * f64::from(extent.saturating_sub(1))).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "scaled lies in 0..extent"
    )]
    let whole = scaled as u32;
    whole
}

fn whole_steps(steps: f64) -> i32 {
    let rounded = steps
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX));
    #[expect(clippy::cast_possible_truncation, reason = "clamped to the i32 range")]
    let whole = rounded as i32;
    match whole {
        0 if steps < 0.0 => -1,
        0 => 1,
        whole => whole,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions_land_inside_the_extent() {
        assert_eq!(share(0.0, 2800), 0);
        assert_eq!(share(1.0, 2800), 2799);
        assert_eq!(share(1.7, 2800), 2799);
        assert_eq!(share(0.5, 2801), 1400);
    }

    #[test]
    fn a_fraction_of_a_wheel_step_still_counts_as_one() {
        assert_eq!(whole_steps(0.3), 1);
        assert_eq!(whole_steps(-0.3), -1);
        assert_eq!(whole_steps(2.0), 2);
    }
}
