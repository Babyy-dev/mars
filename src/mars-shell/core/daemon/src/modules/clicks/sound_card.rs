use std::ffi::CStr;
use std::ffi::c_char;
use std::ffi::c_int;
use std::ffi::c_long;
use std::ffi::c_uint;
use std::ffi::c_ulong;
use std::ffi::c_void;
use std::mem;
use std::ptr;
use std::time::Duration;

use rustix::io::Errno;
use thiserror::Error;

use super::sample::CHANNELS;
use super::sample::RATE_HZ;
use crate::util::dynamic_library::DynamicLibrary;
use crate::util::dynamic_library::LoadError;

const LIBASOUND: &CStr = c"libasound.so.2";
const DEVICE: &CStr = c"default";
const PLAYBACK: c_int = 0;
const BLOCKING: c_int = 0;
const FORMAT_S16_LE: c_int = 2;
const ACCESS_RW_INTERLEAVED: c_int = 3;
const RESAMPLE_IF_NEEDED: c_int = 1;
const QUIET_RECOVERY: c_int = 1;
const LATENCY: Duration = Duration::from_millis(20);

type Handle = *mut c_void;
type Open = unsafe extern "C" fn(*mut Handle, *const c_char, c_int, c_int) -> c_int;
type SetParams = unsafe extern "C" fn(Handle, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
type GetParams = unsafe extern "C" fn(Handle, *mut c_ulong, *mut c_ulong) -> c_int;
type WriteInterleaved = unsafe extern "C" fn(Handle, *const c_void, c_ulong) -> c_long;
type Recover = unsafe extern "C" fn(Handle, c_int, c_int) -> c_int;
type PcmCall = unsafe extern "C" fn(Handle) -> c_int;
type FreeConfig = unsafe extern "C" fn() -> c_int;

#[derive(Debug, Error)]
pub(super) enum OutputError {
    #[error("opening the default sound device: {0}")]
    Open(Errno),
    #[error("setting up the default sound device: {0}")]
    Setup(Errno),
    #[error("writing to the default sound device: {0}")]
    Write(Errno),
    #[error("restarting the default sound device: {0}")]
    Restart(Errno),
}

pub(super) struct SoundCard {
    open: Open,
    set_params: SetParams,
    get_params: GetParams,
    write_interleaved: WriteInterleaved,
    recover: Recover,
    stop: PcmCall,
    prepare: PcmCall,
    close: PcmCall,
    free_config: FreeConfig,
    #[expect(
        dead_code,
        reason = "held so the functions above stay loaded; dropped last"
    )]
    library: DynamicLibrary,
}

fn errno(code: c_int) -> Errno {
    Errno::from_raw_os_error(code.saturating_neg())
}

impl SoundCard {
    pub(super) fn load() -> Result<SoundCard, LoadError> {
        let library = DynamicLibrary::open(LIBASOUND)?;
        let found = |name: &CStr| library.symbol(name);
        // SAFETY: each symbol has the C signature asoundlib.h gives it: the type transmuted to.
        unsafe {
            Ok(SoundCard {
                open: mem::transmute::<*mut c_void, Open>(found(c"snd_pcm_open")?),
                set_params: mem::transmute::<*mut c_void, SetParams>(found(c"snd_pcm_set_params")?),
                get_params: mem::transmute::<*mut c_void, GetParams>(found(c"snd_pcm_get_params")?),
                write_interleaved: mem::transmute::<*mut c_void, WriteInterleaved>(found(
                    c"snd_pcm_writei",
                )?),
                recover: mem::transmute::<*mut c_void, Recover>(found(c"snd_pcm_recover")?),
                stop: mem::transmute::<*mut c_void, PcmCall>(found(c"snd_pcm_drop")?),
                prepare: mem::transmute::<*mut c_void, PcmCall>(found(c"snd_pcm_prepare")?),
                close: mem::transmute::<*mut c_void, PcmCall>(found(c"snd_pcm_close")?),
                free_config: mem::transmute::<*mut c_void, FreeConfig>(found(
                    c"snd_config_update_free_global",
                )?),
                library,
            })
        }
    }

    pub(super) fn open(&self) -> Result<Output<'_>, OutputError> {
        let mut pcm: Handle = ptr::null_mut();
        // SAFETY: pcm is a valid place for the handle and DEVICE a C string.
        let opened = unsafe { (self.open)(&raw mut pcm, DEVICE.as_ptr(), PLAYBACK, BLOCKING) };
        if opened < 0 {
            return Err(OutputError::Open(errno(opened)));
        }
        let mut output = Output {
            card: self,
            pcm,
            period_frames: 0,
        };
        output.period_frames = output.set_up()?;
        Ok(output)
    }
}

pub(super) struct Output<'card> {
    card: &'card SoundCard,
    pcm: Handle,
    period_frames: usize,
}

impl Output<'_> {
    fn set_up(&self) -> Result<usize, OutputError> {
        let channels = c_uint::try_from(CHANNELS).expect("two channels fit in a C unsigned int");
        let latency_us =
            c_uint::try_from(LATENCY.as_micros()).expect("a 20 ms latency fits in microseconds");
        // SAFETY: the pcm is open, and the values are ones snd_pcm_set_params takes.
        let set = unsafe {
            (self.card.set_params)(
                self.pcm,
                FORMAT_S16_LE,
                ACCESS_RW_INTERLEAVED,
                channels,
                RATE_HZ,
                RESAMPLE_IF_NEEDED,
                latency_us,
            )
        };
        if set < 0 {
            return Err(OutputError::Setup(errno(set)));
        }
        let mut buffer_frames: c_ulong = 0;
        let mut period_frames: c_ulong = 0;
        // SAFETY: the pcm is set up, and both places are valid for a write.
        let got = unsafe {
            (self.card.get_params)(self.pcm, &raw mut buffer_frames, &raw mut period_frames)
        };
        if got < 0 {
            return Err(OutputError::Setup(errno(got)));
        }
        Ok(usize::try_from(period_frames).expect("a period's frame count fits in usize"))
    }

    #[must_use]
    pub(super) fn period_frames(&self) -> usize {
        self.period_frames
    }

    pub(super) fn stop(&self) {
        // SAFETY: the pcm is open; dropping a pcm that isn't running does nothing.
        unsafe { (self.card.stop)(self.pcm) };
    }

    pub(super) fn prepare(&self) -> Result<(), OutputError> {
        // SAFETY: the pcm is open and set up.
        let prepared = unsafe { (self.card.prepare)(self.pcm) };
        if prepared < 0 {
            return Err(OutputError::Restart(errno(prepared)));
        }
        Ok(())
    }

    pub(super) fn write(&self, pcm: &[i16]) -> Result<(), OutputError> {
        let mut rest = pcm;
        while !rest.is_empty() {
            let frames = c_ulong::try_from(rest.len() / CHANNELS)
                .expect("a period's frame count fits in a C unsigned long");
            // SAFETY: rest holds `frames` whole interleaved frames of the format set up.
            let written =
                unsafe { (self.card.write_interleaved)(self.pcm, rest.as_ptr().cast(), frames) };
            match usize::try_from(written) {
                Ok(frames_written) => rest = &rest[frames_written * CHANNELS..],
                Err(_) => self.recover(written)?,
            }
        }
        Ok(())
    }

    fn recover(&self, failed: c_long) -> Result<(), OutputError> {
        let code = c_int::try_from(failed).expect("ALSA's errors are negative errno values");
        // SAFETY: the pcm is open, and code is the error snd_pcm_writei returned.
        let recovered = unsafe { (self.card.recover)(self.pcm, code, QUIET_RECOVERY) };
        if recovered < 0 {
            return Err(OutputError::Write(errno(code)));
        }
        Ok(())
    }
}

impl Drop for Output<'_> {
    fn drop(&mut self) {
        // SAFETY: the pcm is ours and closed once, and nothing else uses ALSA's configuration.
        unsafe {
            (self.card.close)(self.pcm);
            (self.card.free_config)();
        }
    }
}
