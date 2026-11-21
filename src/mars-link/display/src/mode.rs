use mars_link_pointer::Display;

pub const REFRESH_HZ: u32 = 60;
pub const SCALE_STEPS_PER_UNIT: u32 = 120;
const SMALLEST_SCALE_STEPS: u32 = SCALE_STEPS_PER_UNIT;
const LARGEST_SCALE_STEPS: u32 = 4 * SCALE_STEPS_PER_UNIT;
pub const OUTPUT_PREFIX: &str = "MARSLINK-";
pub const LARGEST_SIDE_PX: u32 = 4096;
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
        let wanted =
            display.density() * SCALE_STEPS_PER_UNIT / mars_link_pointer::display::BASELINE_DENSITY;
        let wanted = wanted.clamp(SMALLEST_SCALE_STEPS, LARGEST_SCALE_STEPS);
        OutputMode {
            width,
            height,
            scale_steps: nearest_whole_scale(width, height, wanted),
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
        self.width <= LARGEST_SIDE_PX && self.height <= LARGEST_SIDE_PX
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

fn whole_logical(width: u32, height: u32, steps: u32) -> bool {
    let width = u64::from(width) * u64::from(SCALE_STEPS_PER_UNIT);
    let height = u64::from(height) * u64::from(SCALE_STEPS_PER_UNIT);
    width % u64::from(steps) == 0 && height % u64::from(steps) == 0
}

fn nearest_whole_scale(width: u32, height: u32, wanted: u32) -> u32 {
    (0..=LARGEST_SCALE_STEPS)
        .flat_map(|distance| [wanted.checked_sub(distance), wanted.checked_add(distance)])
        .flatten()
        .filter(|steps| (SMALLEST_SCALE_STEPS..=LARGEST_SCALE_STEPS).contains(steps))
        .find(|&steps| whole_logical(width, height, steps))
        .unwrap_or(SMALLEST_SCALE_STEPS)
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
        assert_eq!(mode.logical_size(), (876, 1400));
    }

    #[test]
    fn the_scale_moves_to_one_that_gives_whole_logical_pixels() {
        let mode = OutputMode::for_display(&display(1440, 3120, 0, 560));
        let (width, height) = mode.logical_size();
        assert_eq!(
            (width * mode.scale_steps, height * mode.scale_steps),
            (1440 * SCALE_STEPS_PER_UNIT, 3120 * SCALE_STEPS_PER_UNIT)
        );
        assert!((mode.scale() - 3.5).abs() < 0.2, "{}", mode.scale());
    }

    #[test]
    fn odd_sizes_fall_back_to_a_scale_that_divides_them() {
        let mode = OutputMode::for_display(&display(1081, 2401, 0, 420));
        assert!(whole_logical(1081, 2401, mode.scale_steps));
        assert!(mode.scale() >= 1.0);
    }

    #[test]
    fn low_and_high_densities_are_clamped() {
        assert!((OutputMode::for_display(&display(800, 600, 0, 100)).scale() - 1.0).abs() < 1e-9);
        assert!(OutputMode::for_display(&display(3840, 2400, 0, 900)).scale() <= 4.0);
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
