use std::ffi::CStr;
use std::ffi::c_int;
use std::ffi::c_void;
use std::mem;

use crate::util::dynamic_library::LoadError;
use crate::util::libinput::Context;
use crate::util::libinput::Device;
use crate::util::libinput::Handle;
use crate::util::libinput::Libinput;

const GESTURE_SWIPE_BEGIN: c_int = 800;
const GESTURE_SWIPE_UPDATE: c_int = 801;
const GESTURE_SWIPE_END: c_int = 802;

type ToHandle = unsafe extern "C" fn(Handle) -> Handle;
type ToInt = unsafe extern "C" fn(Handle) -> c_int;
type ToFloat = unsafe extern "C" fn(Handle) -> f64;
type ToMicros = unsafe extern "C" fn(Handle) -> u64;
type SetSpeed = unsafe extern "C" fn(Handle, f64) -> c_int;

pub(super) struct Gestures {
    gesture_event: ToHandle,
    finger_count: ToInt,
    dx: ToFloat,
    dy: ToFloat,
    raw_dx: ToFloat,
    raw_dy: ToFloat,
    time_us: ToMicros,
    set_accel_speed: SetSpeed,
    libinput: Libinput,
}

impl Gestures {
    pub(super) fn load() -> Result<Gestures, LoadError> {
        let libinput = Libinput::load()?;
        let found = |name: &CStr| libinput.symbol(name);
        // SAFETY: each symbol has the C signature libinput.h gives it: the type transmuted to.
        unsafe {
            Ok(Gestures {
                gesture_event: mem::transmute::<*mut c_void, ToHandle>(found(
                    c"libinput_event_get_gesture_event",
                )?),
                finger_count: mem::transmute::<*mut c_void, ToInt>(found(
                    c"libinput_event_gesture_get_finger_count",
                )?),
                dx: mem::transmute::<*mut c_void, ToFloat>(found(
                    c"libinput_event_gesture_get_dx",
                )?),
                dy: mem::transmute::<*mut c_void, ToFloat>(found(
                    c"libinput_event_gesture_get_dy",
                )?),
                raw_dx: mem::transmute::<*mut c_void, ToFloat>(found(
                    c"libinput_event_gesture_get_dx_unaccelerated",
                )?),
                raw_dy: mem::transmute::<*mut c_void, ToFloat>(found(
                    c"libinput_event_gesture_get_dy_unaccelerated",
                )?),
                time_us: mem::transmute::<*mut c_void, ToMicros>(found(
                    c"libinput_event_gesture_get_time_usec",
                )?),
                set_accel_speed: mem::transmute::<*mut c_void, SetSpeed>(found(
                    c"libinput_device_config_accel_set_speed",
                )?),
                libinput,
            })
        }
    }

    pub(super) fn open(&self, device_path: &CStr) -> Option<Touchpad<'_>> {
        let (context, device) = self.libinput.open_device(device_path)?;
        Some(Touchpad {
            gestures: self,
            context,
            device,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum SwipeEvent {
    Begin { fingers: i32 },
    Update { dx: f64, dy: f64, raw: RawMove },
    End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RawMove {
    pub dx: f64,
    pub dy: f64,
    pub at_us: u64,
}

pub(super) struct Touchpad<'lib> {
    gestures: &'lib Gestures,
    context: Context<'lib>,
    device: Device<'lib>,
}

impl Touchpad<'_> {
    pub(super) fn set_pointer_speed(&self, speed: f64) {
        // SAFETY: the device belongs to the context, which lives as long as self.
        unsafe { (self.gestures.set_accel_speed)(self.device.as_raw(), speed.clamp(-1.0, 1.0)) };
    }

    #[must_use]
    pub(super) fn wait_until_readable(&self) -> bool {
        self.context.wait_until_readable()
    }

    #[must_use]
    pub(super) fn swipe_events(&self) -> Vec<SwipeEvent> {
        let gestures = self.gestures;
        let mut events = Vec::new();
        self.context.dispatch();
        while let Some(event) = self.context.next_event() {
            // SAFETY: the event is live while borrowed, and a gesture event is part of it.
            let swipe = unsafe {
                let gesture = || (gestures.gesture_event)(event.as_raw());
                match event.kind() {
                    GESTURE_SWIPE_BEGIN => Some(SwipeEvent::Begin {
                        fingers: (gestures.finger_count)(gesture()),
                    }),
                    GESTURE_SWIPE_UPDATE => Some(SwipeEvent::Update {
                        dx: (gestures.dx)(gesture()),
                        dy: (gestures.dy)(gesture()),
                        raw: RawMove {
                            dx: (gestures.raw_dx)(gesture()),
                            dy: (gestures.raw_dy)(gesture()),
                            at_us: (gestures.time_us)(gesture()),
                        },
                    }),
                    GESTURE_SWIPE_END => Some(SwipeEvent::End),
                    _ => None,
                }
            };
            events.extend(swipe);
        }
        events
    }
}
