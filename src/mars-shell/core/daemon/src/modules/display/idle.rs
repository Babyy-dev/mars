use std::fs;
use std::io;
use std::path::Path;

use serde::Deserialize;
use serde::Serialize;

use super::backlight::Backlight;
use super::backlight::BacklightError;
use super::backlight::floor_of;
use super::backlight::read_first;
use super::backlight::read_keyboard;
use crate::util::py;
use crate::util::remove_if_present;

const DIMMED_SCREEN_SHARE: f64 = 0.025;
const KEPT_LEVELS: &str = "mars-idle-dim.json";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Light {
    Screen,
    Keyboard,
}

impl Light {
    #[must_use]
    pub(super) fn parse(arg: &str) -> Option<Light> {
        match arg {
            "screen" => Some(Light::Screen),
            "keyboard" => Some(Light::Keyboard),
            _ => None,
        }
    }

    pub(super) fn read(self) -> Result<Option<Backlight>, BacklightError> {
        match self {
            Light::Screen => read_first(),
            Light::Keyboard => read_keyboard(),
        }
    }

    fn dimmed(self, top: i64) -> i64 {
        match self {
            Light::Screen => floor_of(top).max(py::round(top as f64 * DIMMED_SCREEN_SHARE)),
            Light::Keyboard => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Kept {
    pub device: String,
    pub level: i64,
}

#[derive(Default, Deserialize, Serialize)]
pub(super) struct IdleDim {
    screen: Option<Kept>,
    keyboard: Option<Kept>,
}

impl IdleDim {
    #[must_use]
    pub(super) fn kept_in(runtime: &Path) -> IdleDim {
        fs::read(runtime.join(KEPT_LEVELS))
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    pub(super) fn keep_in(&self, runtime: &Path) -> io::Result<()> {
        let file = runtime.join(KEPT_LEVELS);
        if self.screen.is_none() && self.keyboard.is_none() {
            return remove_if_present(&file);
        }
        fs::write(file, serde_json::to_vec(self)?)
    }

    fn kept(&mut self, light: Light) -> &mut Option<Kept> {
        match light {
            Light::Screen => &mut self.screen,
            Light::Keyboard => &mut self.keyboard,
        }
    }

    pub(super) fn level_to_set(&mut self, light: Light, now: &Backlight) -> Option<i64> {
        let dimmed = light.dimmed(now.max_brightness);
        if self.kept(light).is_some() || now.brightness <= dimmed {
            return None;
        }
        *self.kept(light) = Some(Kept {
            device: now.name.clone(),
            level: now.brightness,
        });
        Some(dimmed)
    }

    pub(super) fn take_kept(&mut self) -> Vec<Kept> {
        [self.screen.take(), self.keyboard.take()]
            .into_iter()
            .flatten()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(brightness: i64, max_brightness: i64) -> Backlight {
        Backlight {
            name: "light".into(),
            brightness,
            max_brightness,
        }
    }

    fn kept(level: i64) -> Kept {
        Kept {
            device: "light".into(),
            level,
        }
    }

    #[test]
    fn the_screen_dims_to_a_share_of_its_own_range() {
        for (top, dimmed) in [(400, 10), (96_000, 2400), (15, 1), (7, 1)] {
            let mut idle = IdleDim::default();
            assert_eq!(
                idle.level_to_set(Light::Screen, &light(top, top)),
                Some(dimmed),
                "max {top}"
            );
        }
    }

    #[test]
    fn a_light_already_that_dim_is_left_alone_and_not_restored() {
        let mut idle = IdleDim::default();
        assert_eq!(idle.level_to_set(Light::Screen, &light(8, 400)), None);
        assert_eq!(idle.level_to_set(Light::Keyboard, &light(0, 3)), None);
        assert_eq!(idle.take_kept(), []);
    }

    #[test]
    fn a_second_dim_keeps_the_level_from_before_the_first() {
        let mut idle = IdleDim::default();
        assert_eq!(idle.level_to_set(Light::Screen, &light(200, 400)), Some(10));
        assert_eq!(idle.level_to_set(Light::Screen, &light(10, 400)), None);
        assert_eq!(idle.level_to_set(Light::Keyboard, &light(2, 3)), Some(0));
        assert_eq!(idle.take_kept(), [kept(200), kept(2)]);
        assert_eq!(idle.take_kept(), []);
    }

    #[test]
    fn kept_levels_outlive_the_core_and_the_file_goes_once_they_are_put_back() {
        let runtime = std::env::temp_dir().join(format!("mars-idle-dim-{}", std::process::id()));
        fs::create_dir_all(&runtime).unwrap();
        let mut idle = IdleDim::default();
        idle.level_to_set(Light::Screen, &light(200, 400));
        idle.keep_in(&runtime).unwrap();
        let mut restarted = IdleDim::kept_in(&runtime);
        assert_eq!(restarted.take_kept(), [kept(200)]);
        restarted.keep_in(&runtime).unwrap();
        assert!(!runtime.join(KEPT_LEVELS).exists());
        fs::remove_dir_all(&runtime).unwrap();
    }
}
