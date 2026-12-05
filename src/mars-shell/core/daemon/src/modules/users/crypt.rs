use std::ffi::CStr;
use std::ffi::c_char;
use std::ffi::c_int;
use std::ffi::c_ulong;
use std::ffi::c_void;
use std::hint;
use std::mem;
use std::ptr;

use thiserror::Error;

use super::secret::Secret;
use crate::util::dynamic_library::{DynamicLibrary, LoadError};

const LIBCRYPT: &CStr = c"libcrypt.so.2";
const YESCRYPT: &CStr = c"$y$";
const DEFAULT_COST: c_ulong = 0;
const SETTING_BYTES: usize = 192;
const WORK_AREA_BYTES: usize = 32_768;
const C_STRING_END: u8 = 0;

type MakeSetting = unsafe extern "C" fn(
    *const c_char,
    c_ulong,
    *const c_char,
    c_int,
    *mut c_char,
    c_int,
) -> *mut c_char;
type Hash = unsafe extern "C" fn(*const c_char, *const c_char, *mut c_void, c_int) -> *mut c_char;

#[derive(Debug, Error)]
pub(super) enum CryptError {
    #[error(transparent)]
    Load(#[from] LoadError),
    #[error("a password can't hold a NUL byte")]
    Nul,
    #[error("libcrypt made no yescrypt setting")]
    NoSetting,
    #[error("libcrypt couldn't hash the password")]
    NoHash,
    #[error("libcrypt's hash isn't yescrypt")]
    NotYescrypt,
}

#[repr(C, align(16))]
struct WorkArea([u8; WORK_AREA_BYTES]);

impl Drop for WorkArea {
    fn drop(&mut self) {
        self.0.fill(0);
        hint::black_box(&self.0);
    }
}

pub(super) fn yescrypt_hash(password: &Secret) -> Result<String, CryptError> {
    if password.as_bytes().contains(&C_STRING_END) {
        return Err(CryptError::Nul);
    }
    let library = DynamicLibrary::open(LIBCRYPT)?;
    // SAFETY: each symbol has the C signature crypt.h gives it: the type transmuted to.
    let (make_setting, hash) = unsafe {
        (
            mem::transmute::<*mut c_void, MakeSetting>(library.symbol(c"crypt_gensalt_rn")?),
            mem::transmute::<*mut c_void, Hash>(library.symbol(c"crypt_rn")?),
        )
    };
    let mut setting = [0_u8; SETTING_BYTES];
    // SAFETY: a C string prefix, no random bytes of ours (libcrypt draws its own), and an output buffer exactly as long as the size passed.
    let made = unsafe {
        make_setting(
            YESCRYPT.as_ptr(),
            DEFAULT_COST,
            ptr::null(),
            0,
            setting.as_mut_ptr().cast(),
            c_size(SETTING_BYTES),
        )
    };
    if made.is_null() {
        return Err(CryptError::NoSetting);
    }
    let phrase = password.ended_by(C_STRING_END);
    // SAFETY: WorkArea is a plain byte array, so all-zero bytes are a valid value.
    let mut work_area = unsafe { Box::<WorkArea>::new_zeroed().assume_init() };
    // SAFETY: phrase and setting are NUL-terminated; the work area is zeroed, 16-byte aligned and as large as struct crypt_data, the size crypt_rn is told.
    let hashed = unsafe {
        hash(
            phrase.as_bytes().as_ptr().cast(),
            setting.as_ptr().cast(),
            work_area.0.as_mut_ptr().cast(),
            c_size(WORK_AREA_BYTES),
        )
    };
    if hashed.is_null() {
        return Err(CryptError::NoHash);
    }
    // SAFETY: crypt_rn returned a NUL-terminated string inside the work area, still alive here.
    let text = unsafe { CStr::from_ptr(hashed) };
    if !text.to_bytes().starts_with(YESCRYPT.to_bytes()) {
        return Err(CryptError::NotYescrypt);
    }
    text.to_str()
        .map(str::to_string)
        .map_err(|_| CryptError::NotYescrypt)
}

fn c_size(bytes: usize) -> c_int {
    c_int::try_from(bytes).expect("the buffers handed to libcrypt are a few KiB")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_is_yescrypt_and_hides_the_password() {
        let password = Secret::from_text("correct horse".into());
        let hashed = yescrypt_hash(&password).unwrap();
        assert!(hashed.starts_with("$y$"));
        assert!(!hashed.contains("correct horse"));
    }

    #[test]
    fn a_nul_in_the_password_is_refused() {
        let password = Secret::from_text("a\0b".into());
        assert!(matches!(yescrypt_hash(&password), Err(CryptError::Nul)));
    }
}
