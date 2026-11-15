use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::OnceLock;

type CbrtFn = unsafe extern "C" fn(f64) -> f64;

const RTLD_LAZY: i32 = 1;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlopen(file: *const c_char, mode: i32) -> *mut c_void;
}

fn glibc_cbrt() -> Option<CbrtFn> {
    static GLIBC: OnceLock<Option<CbrtFn>> = OnceLock::new();
    *GLIBC.get_or_init(|| {
        // SAFETY: dlopen and dlsym get NUL-terminated strings; libm's cbrt is double(double).
        unsafe {
            let mut symbol = dlsym(ptr::null_mut(), c"cbrt".as_ptr());
            if symbol.is_null() {
                let libm = dlopen(c"libm.so.6".as_ptr(), RTLD_LAZY);
                if !libm.is_null() {
                    symbol = dlsym(libm, c"cbrt".as_ptr());
                }
            }
            (!symbol.is_null()).then(|| std::mem::transmute::<*mut c_void, CbrtFn>(symbol))
        }
    })
}

pub(super) fn cbrt(x: f64) -> f64 {
    match glibc_cbrt() {
        // SAFETY: cbrt is a pure function of a double.
        Some(glibc) => unsafe { glibc(x) },
        None => x.cbrt(),
    }
}
