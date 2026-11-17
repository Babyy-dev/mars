use std::ffi::CStr;
use std::ffi::c_int;
use std::ffi::c_void;
use std::mem;
use std::os::fd::BorrowedFd;

use crate::util::dynamic_library::LoadError;
use crate::util::libinput::Context;
use crate::util::libinput::Handle;
use crate::util::libinput::Libinput;
use crate::util::libinput::SeatError;

const SEAT: &CStr = c"seat0";
const DEVICE_ADDED: c_int = 1;
const KEYBOARD_KEY: c_int = 300;
const POINTER_BUTTON: c_int = 402;
const PRESSED: c_int = 1;
const TAP_ENABLED: c_int = 1;

type ToHandle = unsafe extern "C" fn(Handle) -> Handle;
type ToInt = unsafe extern "C" fn(Handle) -> c_int;
type ToCode = unsafe extern "C" fn(Handle) -> u32;
type SetInt = unsafe extern "C" fn(Handle, c_int) -> c_int;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Input {
    Key(u32),
    Button(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Motion {
    Down,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Press {
    pub input: Input,
    pub motion: Motion,
}

fn motion(state: c_int) -> Motion {
    if state == PRESSED {
        Motion::Down
    } else {
        Motion::Up
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tapping {
    Clicks,
    Off,
}

pub(super) struct PressReader {
    keyboard_event: ToHandle,
    key: ToCode,
    key_state: ToInt,
    pointer_event: ToHandle,
    button: ToCode,
    button_state: ToInt,
    event_device: ToHandle,
    tap_finger_count: ToInt,
    tap_set_enabled: SetInt,
    libinput: Libinput,
}

impl PressReader {
    pub(super) fn load() -> Result<PressReader, LoadError> {
        let libinput = Libinput::load()?;
        let found = |name: &CStr| libinput.symbol(name);
        // SAFETY: each symbol has the C signature libinput.h gives it: the type transmuted to.
        unsafe {
            Ok(PressReader {
                keyboard_event: mem::transmute::<*mut c_void, ToHandle>(found(
                    c"libinput_event_get_keyboard_event",
                )?),
                key: mem::transmute::<*mut c_void, ToCode>(found(
                    c"libinput_event_keyboard_get_key",
                )?),
                key_state: mem::transmute::<*mut c_void, ToInt>(found(
                    c"libinput_event_keyboard_get_key_state",
                )?),
                pointer_event: mem::transmute::<*mut c_void, ToHandle>(found(
                    c"libinput_event_get_pointer_event",
                )?),
                button: mem::transmute::<*mut c_void, ToCode>(found(
                    c"libinput_event_pointer_get_button",
                )?),
                button_state: mem::transmute::<*mut c_void, ToInt>(found(
                    c"libinput_event_pointer_get_button_state",
                )?),
                event_device: mem::transmute::<*mut c_void, ToHandle>(found(
                    c"libinput_event_get_device",
                )?),
                tap_finger_count: mem::transmute::<*mut c_void, ToInt>(found(
                    c"libinput_device_config_tap_get_finger_count",
                )?),
                tap_set_enabled: mem::transmute::<*mut c_void, SetInt>(found(
                    c"libinput_device_config_tap_set_enabled",
                )?),
                libinput,
            })
        }
    }

    pub(super) fn open(&self, tapping: Tapping) -> Result<Presses<'_>, SeatError> {
        Ok(Presses {
            reader: self,
            context: self.libinput.open_seat(SEAT)?,
            tapping,
        })
    }
}

pub(super) struct Presses<'lib> {
    reader: &'lib PressReader,
    context: Context<'lib>,
    tapping: Tapping,
}

impl Presses<'_> {
    #[must_use]
    pub(super) fn as_fd(&self) -> BorrowedFd<'_> {
        self.context.as_fd()
    }

    #[must_use]
    pub(super) fn read(&self) -> Vec<Press> {
        let reader = self.reader;
        let mut presses = Vec::new();
        self.context.dispatch();
        while let Some(event) = self.context.next_event() {
            let raw = event.as_raw();
            // SAFETY: the event is live while borrowed; its parts are asked for by its own kind.
            unsafe {
                match event.kind() {
                    DEVICE_ADDED if self.tapping == Tapping::Clicks => {
                        let device = (reader.event_device)(raw);
                        if (reader.tap_finger_count)(device) > 0 {
                            (reader.tap_set_enabled)(device, TAP_ENABLED);
                        }
                    }
                    KEYBOARD_KEY => {
                        let key = (reader.keyboard_event)(raw);
                        presses.push(Press {
                            input: Input::Key((reader.key)(key)),
                            motion: motion((reader.key_state)(key)),
                        });
                    }
                    POINTER_BUTTON => {
                        let pointer = (reader.pointer_event)(raw);
                        presses.push(Press {
                            input: Input::Button((reader.button)(pointer)),
                            motion: motion((reader.button_state)(pointer)),
                        });
                    }
                    _ => {}
                }
            }
        }
        presses
    }
}
