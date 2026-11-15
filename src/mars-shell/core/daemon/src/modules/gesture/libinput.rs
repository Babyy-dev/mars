use std::ffi::CStr;
use std::ffi::c_char;
use std::ffi::c_int;
use std::ffi::c_void;
use std::mem;
use std::os::fd::FromRawFd;
use std::os::fd::IntoRawFd;
use std::os::fd::OwnedFd;
use std::ptr;

use rustix::fs::Mode;
use rustix::fs::OFlags;
use thiserror::Error;

const RTLD_NOW: c_int = 2;
const POLLIN: i16 = 1;
const WAIT_FOREVER: c_int = -1;

const GESTURE_SWIPE_BEGIN: c_int = 800;
const GESTURE_SWIPE_UPDATE: c_int = 801;
const GESTURE_SWIPE_END: c_int = 802;

type Handle = *mut c_void;

#[repr(C)]
struct Interface {
    open_restricted: unsafe extern "C" fn(*const c_char, c_int, *mut c_void) -> c_int,
    close_restricted: unsafe extern "C" fn(c_int, *mut c_void),
}

unsafe extern "C" fn open_restricted(
    path: *const c_char,
    flags: c_int,
    _user_data: *mut c_void,
) -> c_int {
    // SAFETY: libinput passes a NUL-terminated path that lives for this call.
    let path = unsafe { CStr::from_ptr(path) };
    let flags = OFlags::from_bits_retain(flags.cast_unsigned()) | OFlags::CLOEXEC;
    match rustix::fs::open(path, flags, Mode::empty()) {
        Ok(fd) => fd.into_raw_fd(),
        Err(error) => -error.raw_os_error(),
    }
}

unsafe extern "C" fn close_restricted(fd: c_int, _user_data: *mut c_void) {
    // SAFETY: libinput hands back, once, an fd that open_restricted opened and gave away.
    drop(unsafe { OwnedFd::from_raw_fd(fd) });
}

static INTERFACE: Interface = Interface {
    open_restricted,
    close_restricted,
};

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn poll(fds: *mut PollFd, count: u64, timeout_ms: c_int) -> c_int;
}

type CreateContext = unsafe extern "C" fn(*const Interface, *mut c_void) -> Handle;
type AddDevice = unsafe extern "C" fn(Handle, *const c_char) -> Handle;
type ToHandle = unsafe extern "C" fn(Handle) -> Handle;
type ToInt = unsafe extern "C" fn(Handle) -> c_int;
type ToFloat = unsafe extern "C" fn(Handle) -> f64;
type ToMicros = unsafe extern "C" fn(Handle) -> u64;
type Destroy = unsafe extern "C" fn(Handle);
type SetSpeed = unsafe extern "C" fn(Handle, f64) -> c_int;

pub(super) struct Libinput {
    create_context: CreateContext,
    add_device: AddDevice,
    unref: ToHandle,
    get_fd: ToInt,
    dispatch: ToInt,
    get_event: ToHandle,
    event_type: ToInt,
    event_destroy: Destroy,
    gesture_event: ToHandle,
    finger_count: ToInt,
    dx: ToFloat,
    dy: ToFloat,
    raw_dx: ToFloat,
    raw_dy: ToFloat,
    time_us: ToMicros,
    set_accel_speed: SetSpeed,
}

#[derive(Debug, Error)]
pub(super) enum LoadError {
    #[error("libinput.so.10 isn't there")]
    LibraryMissing,
    #[error("libinput has no {0}")]
    SymbolMissing(String),
}

fn symbol(library: *mut c_void, name: &CStr) -> Result<*mut c_void, LoadError> {
    // SAFETY: library is a live dlopen handle and name a C string.
    let found = unsafe { dlsym(library, name.as_ptr()) };
    if found.is_null() {
        return Err(LoadError::SymbolMissing(
            name.to_string_lossy().into_owned(),
        ));
    }
    Ok(found)
}

impl Libinput {
    pub(super) fn load() -> Result<Libinput, LoadError> {
        // SAFETY: a C string and a valid mode; loading libinput runs no code of ours.
        let library = unsafe { dlopen(c"libinput.so.10".as_ptr(), RTLD_NOW) };
        if library.is_null() {
            return Err(LoadError::LibraryMissing);
        }
        let found = |name: &CStr| symbol(library, name);
        // SAFETY: each symbol has the C signature libinput.h gives it: the type transmuted to.
        unsafe {
            Ok(Libinput {
                create_context: mem::transmute::<*mut c_void, CreateContext>(found(
                    c"libinput_path_create_context",
                )?),
                add_device: mem::transmute::<*mut c_void, AddDevice>(found(
                    c"libinput_path_add_device",
                )?),
                unref: mem::transmute::<*mut c_void, ToHandle>(found(c"libinput_unref")?),
                get_fd: mem::transmute::<*mut c_void, ToInt>(found(c"libinput_get_fd")?),
                dispatch: mem::transmute::<*mut c_void, ToInt>(found(c"libinput_dispatch")?),
                get_event: mem::transmute::<*mut c_void, ToHandle>(found(c"libinput_get_event")?),
                event_type: mem::transmute::<*mut c_void, ToInt>(found(
                    c"libinput_event_get_type",
                )?),
                event_destroy: mem::transmute::<*mut c_void, Destroy>(found(
                    c"libinput_event_destroy",
                )?),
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
            })
        }
    }

    pub(super) fn open(&self, device_path: &CStr) -> Option<Touchpad<'_>> {
        // SAFETY: the interface is static, so it outlives the context.
        let context = unsafe { (self.create_context)(&raw const INTERFACE, ptr::null_mut()) };
        if context.is_null() {
            return None;
        }
        // SAFETY: context is a live path context and device_path a C string.
        let device = unsafe { (self.add_device)(context, device_path.as_ptr()) };
        if device.is_null() {
            // SAFETY: the context is ours and nothing else holds it.
            unsafe { (self.unref)(context) };
            return None;
        }
        // SAFETY: context is a live path context.
        let fd = unsafe { (self.get_fd)(context) };
        Some(Touchpad {
            library: self,
            context,
            device,
            fd,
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
    library: &'lib Libinput,
    context: Handle,
    device: Handle,
    fd: c_int,
}

impl Touchpad<'_> {
    pub(super) fn set_pointer_speed(&self, speed: f64) {
        // SAFETY: the device belongs to the context, which lives as long as self.
        unsafe { (self.library.set_accel_speed)(self.device, speed.clamp(-1.0, 1.0)) };
    }

    #[must_use]
    pub(super) fn wait_until_readable(&self) -> bool {
        let mut poll_fd = PollFd {
            fd: self.fd,
            events: POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd; the fd stays open while the context lives.
        unsafe { poll(&raw mut poll_fd, 1, WAIT_FOREVER) > 0 }
    }

    #[must_use]
    pub(super) fn swipe_events(&self) -> Vec<SwipeEvent> {
        let library = self.library;
        let mut events = Vec::new();
        // SAFETY: the context is live as long as self.
        unsafe { (library.dispatch)(self.context) };
        loop {
            // SAFETY: the context is live as long as self.
            let event = unsafe { (library.get_event)(self.context) };
            if event.is_null() {
                return events;
            }
            // SAFETY: event is live until event_destroy below, its last use.
            unsafe {
                let kind = (library.event_type)(event);
                let gesture = || (library.gesture_event)(event);
                let swipe = match kind {
                    GESTURE_SWIPE_BEGIN => Some(SwipeEvent::Begin {
                        fingers: (library.finger_count)(gesture()),
                    }),
                    GESTURE_SWIPE_UPDATE => Some(SwipeEvent::Update {
                        dx: (library.dx)(gesture()),
                        dy: (library.dy)(gesture()),
                        raw: RawMove {
                            dx: (library.raw_dx)(gesture()),
                            dy: (library.raw_dy)(gesture()),
                            at_us: (library.time_us)(gesture()),
                        },
                    }),
                    GESTURE_SWIPE_END => Some(SwipeEvent::End),
                    _ => None,
                };
                events.extend(swipe);
                (library.event_destroy)(event);
            }
        }
    }
}

impl Drop for Touchpad<'_> {
    fn drop(&mut self) {
        // SAFETY: the context is ours and nothing of it is used after this.
        unsafe { (self.library.unref)(self.context) };
    }
}
