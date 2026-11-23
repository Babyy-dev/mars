use mars_link_pointer::Display;
use mars_link_pointer::display::SCALE_STEPS_PER_UNIT;

pub const REFRESH_HZ: u32 = 60;
pub const OUTPUT_PREFIX: &str = "MARSLINK-";
pub const ENCODER_LARGEST_SIDE_PX: u32 = 4096;
const NAME_KEY_CHARS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputMode {
    pub width: u32,
    pub height: u32,
    scale_steps: u32,
}

impl OutputMode {
    #[must_use]
    pub fn for_display(display: &Display) -> Self {
        let width = display_px(display.width_px());
        let height = display_px(display.height_px());
        OutputMode {
            width,
            height,
            scale_steps: display.scale_steps(),
        }
    }

    #[must_use]
    pub fn scale(&self) -> f64 {
        f64::from(self.scale_steps) / f64::from(SCALE_STEPS_PER_UNIT)
    }

    #[must_use]
    pub fn logical_size(&self) -> (u32, u32) {
        (
            self.width * SCALE_STEPS_PER_UNIT / self.scale_steps,
            self.height * SCALE_STEPS_PER_UNIT / self.scale_steps,
        )
    }

    #[must_use]
    pub fn fits_the_encoder(&self) -> bool {
        self.width <= ENCODER_LARGEST_SIDE_PX && self.height <= ENCODER_LARGEST_SIDE_PX
    }

    #[must_use]
    pub fn mode_text(&self) -> String {
        format!("{}x{}@{REFRESH_HZ}", self.width, self.height)
    }
}

fn display_px(px: f64) -> u32 {
    let rounded = px.round().max(1.0);
    if rounded >= f64::from(u32::MAX) {
        return u32::MAX;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rounded is a positive whole number below u32::MAX"
    )]
    let whole = rounded as u32;
    whole
}

#[must_use]
pub fn output_name(device_key: &str) -> String {
    let short: String = device_key
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(NAME_KEY_CHARS)
        .collect();
    format!("{OUTPUT_PREFIX}{short}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(width: u32, height: u32, rotation: u32, density: u32) -> Display {
        Display::new(width, height, rotation, density).expect("valid")
    }

    #[test]
    fn a_tablet_at_double_density_gets_scale_two() {
        let mode = OutputMode::for_display(&display(2800, 1752, 0, 320));
        assert_eq!(mode.mode_text(), "2800x1752@60");
        assert!((mode.scale() - 2.0).abs() < f64::EPSILON);
        assert_eq!(mode.logical_size(), (1400, 876));
    }

    #[test]
    fn a_turned_tablet_swaps_its_mode() {
        let mode = OutputMode::for_display(&display(1752, 2800, 90, 320));
        assert_eq!(mode.mode_text(), "1752x2800@60");
        assert!((mode.scale() - 2.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_phone_output_is_a_little_smaller_than_its_android_size() {
        let phone = display(1080, 2400, 0, 420);
        assert_eq!(OutputMode::for_display(&phone).logical_size(), (405, 900));
        assert_eq!(phone.logical_size(), (411, 914));
    }

    #[test]
    fn a_screen_wider_than_the_encoder_takes_does_not_fit() {
        assert!(OutputMode::for_display(&display(4096, 2304, 0, 320)).fits_the_encoder());
        assert!(!OutputMode::for_display(&display(4097, 2304, 0, 320)).fits_the_encoder());
        assert!(!OutputMode::for_display(&display(2304, 16_384, 90, 320)).fits_the_encoder());
    }

    #[test]
    fn output_names_take_the_start_of_the_key_without_punctuation() {
        assert_eq!(output_name("a-b_cdEFgh123"), "MARSLINK-abcdEFgh");
    }
}
