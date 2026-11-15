use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;

use thiserror::Error;

use crate::util::py;

const FLOOR_SHARE: f64 = 0.01;
const STEP_PERCENT: i64 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Direction {
    Up,
    Down,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Step {
    pub direction: Direction,
    pub percent: i64,
}

impl Step {
    #[must_use]
    pub(crate) fn parse(arg: &str) -> Option<Step> {
        let direction = match arg {
            "up" => Direction::Up,
            "down" => Direction::Down,
            _ if arg.starts_with('-') => Direction::Down,
            _ => Direction::Up,
        };
        let percent = match arg {
            "up" | "down" => STEP_PERCENT,
            _ => py::int(arg)?.abs(),
        };
        Some(Step { direction, percent })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stepped {
    AtTop,
    AtFloor,
    Brightnessctl(Vec<String>),
}

#[must_use]
pub(crate) fn step_command(backlight: &Backlight, step: Step) -> Stepped {
    let floor = floor_of(backlight.max_brightness);
    let change = match step.direction {
        Direction::Up if backlight.brightness >= backlight.max_brightness => return Stepped::AtTop,
        Direction::Down if backlight.brightness <= floor => return Stepped::AtFloor,
        Direction::Up => format!("+{}%", step.percent),
        Direction::Down => format!("{}%-", step.percent),
    };
    Stepped::Brightnessctl(vec![
        "-q".into(),
        "-d".into(),
        backlight.name.clone(),
        format!("--min-value={floor}"),
        "set".into(),
        change,
    ])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Backlight {
    pub name: String,
    pub brightness: i64,
    pub max_brightness: i64,
}

#[derive(Debug, Error)]
pub(crate) enum BacklightError {
    #[error("{}: not a number", .0.display())]
    Unreadable(PathBuf),
    #[error("brightnessctl: {0}")]
    Spawn(io::Error),
    #[error("brightnessctl failed ({0})")]
    Failed(std::process::ExitStatus),
}

#[must_use]
pub(super) fn sysroot() -> PathBuf {
    env::var_os("MARS_SYSROOT")
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

#[must_use]
pub(super) fn first_backlight(root: &Path) -> Option<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(root.join("sys/class/backlight"))
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    all.sort();
    all.into_iter().next()
}

#[must_use]
pub(super) fn read_int(path: &Path) -> Option<i64> {
    py::int(&fs::read_to_string(path).ok()?)
}

#[must_use]
pub(crate) fn floor_of(top: i64) -> i64 {
    1.max(py::round(top as f64 * FLOOR_SHARE))
}

pub(crate) fn read_first() -> Result<Option<Backlight>, BacklightError> {
    let Some(dev) = first_backlight(&sysroot()) else {
        return Ok(None);
    };
    let number = |file: &str| {
        let path = dev.join(file);
        read_int(&path).ok_or(BacklightError::Unreadable(path))
    };
    Ok(Some(Backlight {
        name: dev
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        brightness: number("brightness")?,
        max_brightness: number("max_brightness")?,
    }))
}

pub(crate) fn brightnessctl(args: &[String]) -> Result<(), BacklightError> {
    let status = Command::new("brightnessctl")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(BacklightError::Spawn)?;
    if status.success() {
        Ok(())
    } else {
        Err(BacklightError::Failed(status))
    }
}

pub(super) fn set_value(backlight: &Backlight, value: i64) -> Result<(), BacklightError> {
    brightnessctl(&[
        "-q".into(),
        "-d".into(),
        backlight.name.clone(),
        "set".into(),
        value.to_string(),
    ])
}

pub(super) fn step(step: Step) -> Result<(), BacklightError> {
    let Some(backlight) = read_first()? else {
        return Ok(());
    };
    match step_command(&backlight, step) {
        Stepped::Brightnessctl(args) => brightnessctl(&args),
        Stepped::AtTop | Stepped::AtFloor => Ok(()),
    }
}

pub(super) fn set_share(share: f64) -> Result<(), BacklightError> {
    let Some(backlight) = read_first()? else {
        return Ok(());
    };
    let top = backlight.max_brightness;
    let wanted = py::round(share.clamp(0.0, 1.0) * top as f64).max(floor_of(top));
    brightnessctl(&[
        "-q".into(),
        "-d".into(),
        backlight.name,
        "set".into(),
        wanted.to_string(),
    ])
}
