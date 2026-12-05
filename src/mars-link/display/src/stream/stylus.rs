use std::io;

use evdev::AbsInfo;
use evdev::AbsoluteAxisCode;
use evdev::AttributeSet;
use evdev::BusType;
use evdev::EventType;
use evdev::InputEvent;
use evdev::InputId;
use evdev::KeyCode;
use evdev::PropType;
use evdev::UinputAbsSetup;
use evdev::uinput::VirtualDevice;

use crate::pen::PRESSURE_STEPS;
use crate::pen::Pen;
use crate::pen::PenAct;
use crate::pen::PenButton;
use crate::pen::PenSample;
use crate::pen::PenTool;
use crate::pen::TILT_DEGREES;
use crate::pen::device_name;
use crate::pen::whole;

const MM_PER_INCH: f64 = 25.4;
const BASELINE_DPI: f64 = 160.0;
const UNITS_PER_RADIAN: i32 = 57;
const VENDOR: u16 = 0x6d6c;
const PRODUCT: u16 = 0x0001;

pub(crate) struct Stylus {
    device: VirtualDevice,
    pen: Pen,
    extent: (u32, u32),
}

impl Stylus {
    pub(crate) fn new(output: &str, extent: (u32, u32), scale: f64) -> io::Result<Self> {
        let name = device_name(output);
        let units_per_mm = resolution(scale);
        let mut keys = AttributeSet::<KeyCode>::new();
        for key in [
            KeyCode::BTN_TOOL_PEN,
            KeyCode::BTN_TOOL_RUBBER,
            KeyCode::BTN_TOUCH,
            KeyCode::BTN_STYLUS,
            KeyCode::BTN_STYLUS2,
        ] {
            keys.insert(key);
        }
        let mut properties = AttributeSet::<PropType>::new();
        properties.insert(PropType::DIRECT);
        let axis = |code, minimum, maximum, resolution| {
            UinputAbsSetup::new(code, AbsInfo::new(0, minimum, maximum, 0, 0, resolution))
        };
        let device = VirtualDevice::builder()?
            .name(&name)
            .input_id(InputId::new(BusType::BUS_VIRTUAL, VENDOR, PRODUCT, 1))
            .with_keys(&keys)?
            .with_properties(&properties)?
            .with_absolute_axis(&axis(
                AbsoluteAxisCode::ABS_X,
                0,
                last_px(extent.0),
                units_per_mm,
            ))?
            .with_absolute_axis(&axis(
                AbsoluteAxisCode::ABS_Y,
                0,
                last_px(extent.1),
                units_per_mm,
            ))?
            .with_absolute_axis(&axis(AbsoluteAxisCode::ABS_PRESSURE, 0, PRESSURE_STEPS, 0))?
            .with_absolute_axis(&axis(AbsoluteAxisCode::ABS_DISTANCE, 0, 1, 0))?
            .with_absolute_axis(&axis(
                AbsoluteAxisCode::ABS_TILT_X,
                -TILT_DEGREES,
                TILT_DEGREES,
                UNITS_PER_RADIAN,
            ))?
            .with_absolute_axis(&axis(
                AbsoluteAxisCode::ABS_TILT_Y,
                -TILT_DEGREES,
                TILT_DEGREES,
                UNITS_PER_RADIAN,
            ))?
            .build()?;
        log::info!("a pen for {output} is {name}");
        Ok(Stylus {
            device,
            pen: Pen::default(),
            extent,
        })
    }

    pub(crate) fn play(&mut self, sample: &PenSample) {
        let acts = self.pen.act(sample);
        self.emit(&acts);
    }

    pub(crate) fn leave(&mut self) {
        let acts = self.pen.leave();
        self.emit(&acts);
    }

    fn emit(&mut self, acts: &[PenAct]) {
        let mut events = Vec::new();
        for act in acts {
            match *act {
                PenAct::Report => {
                    if let Err(error) = self.device.emit(&events) {
                        log::debug!("the pen's report was refused: {error}");
                    }
                    events.clear();
                }
                act => self.events(act, &mut events),
            }
        }
    }

    fn events(&self, act: PenAct, events: &mut Vec<InputEvent>) {
        let absolute =
            |code: AbsoluteAxisCode, value| InputEvent::new(EventType::ABSOLUTE.0, code.0, value);
        let key =
            |code: KeyCode, down: bool| InputEvent::new(EventType::KEY.0, code.0, i32::from(down));
        match act {
            PenAct::At {
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
            } => {
                events.push(absolute(AbsoluteAxisCode::ABS_X, px(x, self.extent.0)));
                events.push(absolute(AbsoluteAxisCode::ABS_Y, px(y, self.extent.1)));
                events.push(absolute(AbsoluteAxisCode::ABS_PRESSURE, pressure));
                events.push(absolute(AbsoluteAxisCode::ABS_TILT_X, tilt_x));
                events.push(absolute(AbsoluteAxisCode::ABS_TILT_Y, tilt_y));
            }
            PenAct::Pressure(pressure) => {
                events.push(absolute(AbsoluteAxisCode::ABS_PRESSURE, pressure));
            }
            PenAct::Tool(tool, near) => events.push(key(tool_key(tool), near)),
            PenAct::Touch(down) => events.push(key(KeyCode::BTN_TOUCH, down)),
            PenAct::Button(button, down) => events.push(key(button_key(button), down)),
            PenAct::Report => {}
        }
    }
}

fn tool_key(tool: PenTool) -> KeyCode {
    match tool {
        PenTool::Pen => KeyCode::BTN_TOOL_PEN,
        PenTool::Eraser => KeyCode::BTN_TOOL_RUBBER,
    }
}

fn button_key(button: PenButton) -> KeyCode {
    match button {
        PenButton::Primary => KeyCode::BTN_STYLUS,
        PenButton::Secondary => KeyCode::BTN_STYLUS2,
    }
}

fn last_px(extent: u32) -> i32 {
    i32::try_from(extent.saturating_sub(1)).unwrap_or(i32::MAX)
}

fn px(fraction: f64, extent: u32) -> i32 {
    let last = last_px(extent);
    whole(fraction.clamp(0.0, 1.0) * f64::from(last), 0, last)
}

fn resolution(scale: f64) -> i32 {
    whole(scale * BASELINE_DPI / MM_PER_INCH, 1, 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tablet_at_double_density_has_about_thirteen_units_a_millimetre() {
        assert_eq!(resolution(2.0), 13);
        assert_eq!(resolution(0.0), 1);
    }

    #[test]
    fn fractions_land_on_the_screen() {
        assert_eq!(px(0.0, 2800), 0);
        assert_eq!(px(1.0, 2800), 2799);
        assert_eq!(px(2.0, 2800), 2799);
    }
}
