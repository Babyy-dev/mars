use std::ffi::CStr;
use std::ffi::CString;
use std::ffi::c_char;
use std::ffi::c_int;
use std::ffi::c_void;
use std::mem;
use std::path::Path;
use std::ptr;

use thiserror::Error;

use crate::util::dynamic_library::DynamicLibrary;
use crate::util::dynamic_library::LoadError;

const LIBPAM: &CStr = c"libpam.so.0";
const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}

#[repr(C)]
struct Response {
    text: *mut c_char,
    code: c_int,
}

#[repr(C)]
struct Conversation {
    talk:
        unsafe extern "C" fn(c_int, *mut *const Message, *mut *mut Response, *mut c_void) -> c_int,
    talker: *mut c_void,
}

type Start = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    *const Conversation,
    *const c_char,
    *mut *mut c_void,
) -> c_int;
type Authenticate = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type End = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;

unsafe extern "C" {
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn strdup(text: *const c_char) -> *mut c_char;
}

#[derive(Debug, Error)]
pub(super) enum PamError {
    #[error(transparent)]
    Load(#[from] LoadError),
    #[error("a name or the password holds a NUL byte")]
    Nul,
    #[error("PAM couldn't start the {0} service")]
    Start(String),
}

pub(super) enum Verdict {
    Accepted,
    Refused { notes: Vec<String> },
}

struct Talk<'a> {
    secret: &'a CStr,
    notes: Vec<String>,
}

unsafe extern "C" fn talk(
    count: c_int,
    messages: *mut *const Message,
    responses: *mut *mut Response,
    talker: *mut c_void,
) -> c_int {
    let Ok(count) = usize::try_from(count) else {
        return PAM_CONV_ERR;
    };
    // SAFETY: talker is the Talk that authenticate() passed in, alive for the whole call.
    let talk = unsafe { &mut *talker.cast::<Talk<'_>>() };
    // SAFETY: PAM frees this array and each answer in it with free().
    let answers = unsafe { calloc(count, size_of::<Response>()) }.cast::<Response>();
    if answers.is_null() {
        return PAM_BUF_ERR;
    }
    for index in 0..count {
        // SAFETY: PAM passes `count` message pointers, each to a message with a C string.
        let message = unsafe { &**messages.add(index) };
        match message.style {
            PAM_PROMPT_ECHO_OFF | PAM_PROMPT_ECHO_ON => {
                // SAFETY: index is within the array calloc made; secret is a C string.
                unsafe { (*answers.add(index)).text = strdup(talk.secret.as_ptr()) };
            }
            PAM_ERROR_MSG | PAM_TEXT_INFO if !message.text.is_null() => {
                // SAFETY: a non-null message text is a C string that lives for this call.
                let text = unsafe { CStr::from_ptr(message.text) };
                talk.notes.push(text.to_string_lossy().into_owned());
            }
            _ => {}
        }
    }
    // SAFETY: responses is PAM's out pointer; it takes the array over.
    unsafe { *responses = answers };
    PAM_SUCCESS
}

pub(super) fn authenticate(
    service: &str,
    user: &str,
    secret: &str,
    config_dir: Option<&Path>,
) -> Result<Verdict, PamError> {
    let library = DynamicLibrary::open(LIBPAM)?;
    // SAFETY: each symbol has the C signature security/pam_appl.h gives it: the type transmuted to.
    let (start, authenticate, end) = unsafe {
        (
            mem::transmute::<*mut c_void, Start>(library.symbol(c"pam_start_confdir")?),
            mem::transmute::<*mut c_void, Authenticate>(library.symbol(c"pam_authenticate")?),
            mem::transmute::<*mut c_void, End>(library.symbol(c"pam_end")?),
        )
    };
    let service_name = CString::new(service).map_err(|_| PamError::Nul)?;
    let user_name = CString::new(user).map_err(|_| PamError::Nul)?;
    let config_dir = config_dir
        .map(|dir| CString::new(dir.as_os_str().as_encoded_bytes()))
        .transpose()
        .map_err(|_| PamError::Nul)?;
    let secret = CString::new(secret).map_err(|_| PamError::Nul)?;
    let mut talker = Talk {
        secret: &secret,
        notes: Vec::new(),
    };
    let conversation = Conversation {
        talk,
        talker: (&raw mut talker).cast(),
    };
    let mut handle = ptr::null_mut();
    // SAFETY: C strings and a conversation that outlive the handle; handle is an out pointer.
    let started = unsafe {
        start(
            service_name.as_ptr(),
            user_name.as_ptr(),
            &raw const conversation,
            config_dir.as_ref().map_or(ptr::null(), |dir| dir.as_ptr()),
            &raw mut handle,
        )
    };
    if started != PAM_SUCCESS || handle.is_null() {
        return Err(PamError::Start(service.to_string()));
    }
    // SAFETY: handle is the live handle pam_start_confdir made; flags 0.
    let outcome = unsafe { authenticate(handle, 0) };
    // SAFETY: the same handle, ended once, after its last use.
    unsafe { end(handle, outcome) };
    let notes = mem::take(&mut talker.notes);
    let mut secret = secret.into_bytes_with_nul();
    secret.fill(0);
    if outcome == PAM_SUCCESS {
        return Ok(Verdict::Accepted);
    }
    Ok(Verdict::Refused { notes })
}
