use std::fs::File;
use std::io;
use std::io::Seek;
use std::io::SeekFrom;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::Arc;

use gstreamer as gst;
use gstreamer_allocators as gst_allocators;
use gstreamer_allocators::prelude::*;
use gstreamer_video as gst_video;
use rustix::fs::MemfdFlags;
use rustix::mm::MapFlags;
use rustix::mm::ProtFlags;

pub const XRGB8888: u32 = fourcc(*b"XR24");
pub const ARGB8888: u32 = fourcc(*b"AR24");
pub const XBGR8888: u32 = fourcc(*b"XB24");
pub const ABGR8888: u32 = fourcc(*b"AB24");
pub const LINEAR: u64 = 0;
const BYTES_PER_PIXEL: u32 = 4;

#[derive(Debug, thiserror::Error)]
pub enum PictureError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Os(#[from] rustix::io::Errno),
    #[error("GStreamer: {0}")]
    Gstreamer(#[from] gst::glib::BoolError),
    #[error("{0} is not a 32-bit RGB format")]
    Format(u32),
}

#[must_use]
pub const fn fourcc(code: [u8; 4]) -> u32 {
    u32::from_le_bytes(code)
}

#[must_use]
pub fn rgb_format(code: u32) -> bool {
    [XRGB8888, ARGB8888, XBGR8888, ABGR8888].contains(&code)
}

#[must_use]
pub fn encoder_fourcc(code: u32) -> Option<&'static str> {
    match code {
        XRGB8888 | ARGB8888 => Some("AR24"),
        XBGR8888 => Some("XB24"),
        ABGR8888 => Some("AB24"),
        _ => None,
    }
}

#[must_use]
pub fn drm_format(code: u32, modifier: u64) -> Option<String> {
    let fourcc = encoder_fourcc(code)?;
    if modifier == LINEAR {
        return Some(fourcc.to_owned());
    }
    Some(format!("{fourcc}:0x{modifier:016x}"))
}

pub struct Plane {
    pub fd: OwnedFd,
    pub offset: u32,
    pub stride: u32,
}

pub struct DmaPicture {
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub modifier: u64,
    pub planes: Vec<Plane>,
}

impl DmaPicture {
    #[must_use]
    pub fn drm_format(&self) -> Option<String> {
        drm_format(self.format, self.modifier)
    }
}

pub enum Pixels {
    Gpu(DmaPicture),
    Shared(SharedPicture),
}

pub struct Slot {
    pub pixels: Pixels,
    memory: gst::Memory,
    format: gst_video::VideoFormat,
    offsets: Vec<usize>,
    strides: Vec<i32>,
    held: Arc<()>,
}

struct Held {
    _slot: Arc<()>,
}

impl AsRef<[u8]> for Held {
    fn as_ref(&self) -> &[u8] {
        &[]
    }
}

impl Slot {
    pub fn gpu(picture: DmaPicture) -> Result<Self, PictureError> {
        gst::init().map_err(|error| io::Error::other(error.to_string()))?;
        let first = picture
            .planes
            .first()
            .ok_or(PictureError::Format(picture.format))?;
        let size = fd_size(&first.fd)?;
        let fd = first.fd.try_clone()?;
        let allocator = gst_allocators::DmaBufAllocator::new();
        // SAFETY: fd is a fresh duplicate of a dma-buf descriptor; the memory takes ownership of it.
        let memory = unsafe { allocator.alloc_dmabuf(fd, size)? };
        let offsets = picture
            .planes
            .iter()
            .map(|plane| usize::try_from(plane.offset).unwrap_or(usize::MAX))
            .collect();
        let strides = picture
            .planes
            .iter()
            .map(|plane| i32::try_from(plane.stride).unwrap_or(i32::MAX))
            .collect();
        Ok(Slot {
            pixels: Pixels::Gpu(picture),
            memory,
            format: gst_video::VideoFormat::DmaDrm,
            offsets,
            strides,
            held: Arc::new(()),
        })
    }

    pub fn shared(picture: SharedPicture) -> Result<Self, PictureError> {
        gst::init().map_err(|error| io::Error::other(error.to_string()))?;
        let format = memory_format(picture.format).ok_or(PictureError::Format(picture.format))?;
        let memory = gst::Memory::from_slice(MappedPixels(Arc::clone(&picture.mapped)));
        let stride = i32::try_from(picture.stride).unwrap_or(i32::MAX);
        Ok(Slot {
            pixels: Pixels::Shared(picture),
            memory,
            format,
            offsets: vec![0],
            strides: vec![stride],
            held: Arc::new(()),
        })
    }
    #[must_use]
    pub fn busy(&self) -> bool {
        Arc::strong_count(&self.held) > 1
    }

    pub fn gst_buffer(&self) -> Result<gst::Buffer, PictureError> {
        let mut buffer = gst::Buffer::new();
        let parent = gst::Buffer::from_slice(Held {
            _slot: Arc::clone(&self.held),
        });
        {
            let writable = buffer.get_mut().expect("a new buffer is writable");
            writable.append_memory(self.memory.clone());
            gst_video::VideoMeta::add_full(
                writable,
                gst_video::VideoFrameFlags::empty(),
                self.format,
                self.width(),
                self.height(),
                &self.offsets,
                &self.strides,
            )?;
            gst::ParentBufferMeta::add(writable, &parent);
        }
        Ok(buffer)
    }
}

impl Slot {
    #[must_use]
    pub fn width(&self) -> u32 {
        match &self.pixels {
            Pixels::Gpu(picture) => picture.width,
            Pixels::Shared(picture) => picture.width,
        }
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        match &self.pixels {
            Pixels::Gpu(picture) => picture.height,
            Pixels::Shared(picture) => picture.height,
        }
    }
}

fn fd_size(fd: &OwnedFd) -> Result<usize, PictureError> {
    let mut file = File::from(fd.try_clone()?);
    let end = file.seek(SeekFrom::End(0))?;
    Ok(usize::try_from(end).unwrap_or(usize::MAX))
}

pub struct GbmAllocator {
    device: gbm::Device<File>,
}

impl GbmAllocator {
    pub fn open(node: &Path) -> Result<Self, PictureError> {
        let file = File::options().read(true).write(true).open(node)?;
        Ok(GbmAllocator {
            device: gbm::Device::new(file)?,
        })
    }

    pub fn allocate(
        &self,
        width: u32,
        height: u32,
        format: u32,
        modifiers: &[u64],
    ) -> Result<DmaPicture, PictureError> {
        let code = gbm::Format::try_from(format).map_err(|_| PictureError::Format(format))?;
        let object = self.device.create_buffer_object_with_modifiers2::<()>(
            width,
            height,
            code,
            modifiers
                .iter()
                .map(|&modifier| gbm::Modifier::from(modifier)),
            gbm::BufferObjectFlags::RENDERING,
        )?;
        let count = i32::try_from(object.plane_count()).unwrap_or(0);
        let planes = (0..count)
            .map(|plane| {
                let fd = object
                    .fd_for_plane(plane)
                    .map_err(|error| io::Error::other(error.to_string()))?;
                Ok(Plane {
                    fd,
                    offset: object.offset(plane),
                    stride: object.stride_for_plane(plane),
                })
            })
            .collect::<Result<Vec<_>, PictureError>>()?;
        Ok(DmaPicture {
            width,
            height,
            format,
            modifier: object.modifier().into(),
            planes,
        })
    }
}

pub struct SharedPicture {
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub stride: u32,
    pub size: u32,
    pub memory: OwnedFd,
    mapped: Arc<Mapping>,
}

struct Mapping {
    start: *mut u8,
    length: usize,
}

// SAFETY: the mapping is plain shared memory; GStreamer only reads it while the compositor writes
// another slot, and it is unmapped once, in Drop.
unsafe impl Send for Mapping {}

// SAFETY: as for Send: nothing here writes through the pointer, the compositor does from outside.
unsafe impl Sync for Mapping {}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: start and length are the mapping made in allocate_shared, unmapped only here.
        unsafe { rustix::mm::munmap(self.start.cast(), self.length).ok() };
    }
}

struct MappedPixels(Arc<Mapping>);

impl AsRef<[u8]> for MappedPixels {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: the mapping stays alive while this Arc does and spans length bytes.
        unsafe { std::slice::from_raw_parts(self.0.start, self.0.length) }
    }
}

pub fn allocate_shared(
    width: u32,
    height: u32,
    format: u32,
) -> Result<SharedPicture, PictureError> {
    if !rgb_format(format) {
        return Err(PictureError::Format(format));
    }
    let stride = width * BYTES_PER_PIXEL;
    let size = u64::from(stride) * u64::from(height);
    let length = usize::try_from(size).map_err(|_| PictureError::Format(format))?;
    let memory = rustix::fs::memfd_create("mars-link-display", MemfdFlags::CLOEXEC)?;
    rustix::fs::ftruncate(&memory, size)?;
    // SAFETY: a fresh shared mapping of the whole memfd, owned by Mapping and unmapped in its Drop.
    let start = unsafe {
        rustix::mm::mmap(
            std::ptr::null_mut(),
            length,
            ProtFlags::READ | ProtFlags::WRITE,
            MapFlags::SHARED,
            &memory,
            0,
        )?
    };
    Ok(SharedPicture {
        width,
        height,
        format,
        stride,
        size: u32::try_from(size).map_err(|_| PictureError::Format(format))?,
        memory,
        mapped: Arc::new(Mapping {
            start: start.cast(),
            length,
        }),
    })
}

impl SharedPicture {
    #[must_use]
    pub fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: the mapping spans length bytes and lives as long as self.
        unsafe { std::slice::from_raw_parts_mut(self.mapped.start, self.mapped.length) }
    }
}

#[must_use]
pub fn memory_format(code: u32) -> Option<gst_video::VideoFormat> {
    match code {
        XRGB8888 => Some(gst_video::VideoFormat::Bgrx),
        ARGB8888 => Some(gst_video::VideoFormat::Bgra),
        XBGR8888 => Some(gst_video::VideoFormat::Rgbx),
        ABGR8888 => Some(gst_video::VideoFormat::Rgba),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_are_named_the_way_the_encoder_lists_them() {
        assert_eq!(XRGB8888, 0x3432_5258);
        assert_eq!(drm_format(XRGB8888, LINEAR).as_deref(), Some("AR24"));
        assert_eq!(
            drm_format(XBGR8888, 0x0100_0000_0000_0009).as_deref(),
            Some("XB24:0x0100000000000009")
        );
        assert_eq!(drm_format(fourcc(*b"NV12"), LINEAR), None);
    }
}
