use std::collections::HashMap;

use wayland_client::Connection;
use wayland_client::Dispatch;
use wayland_client::Proxy;
use wayland_client::QueueHandle;
use wayland_client::WEnum;
use wayland_client::backend::ObjectId;
use wayland_client::delegate_noop;
use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use super::pictures::ARGB8888;
use super::pictures::XRGB8888;

const MODIFIER_BYTES: usize = 8;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Constraints {
    pub(crate) size: Option<(u32, u32)>,
    pub(crate) shm_formats: Vec<u32>,
    pub(crate) dmabuf_device: Option<u64>,
    pub(crate) dmabuf_formats: Vec<(u32, Vec<u64>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Ready,
    Failed(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    Unknown,
    BufferConstraints,
    Stopped,
}

#[derive(Default)]
pub(crate) struct Capturing {
    pub(crate) output_names: HashMap<ObjectId, String>,
    collecting: Constraints,
    pub(crate) constraints: Option<Constraints>,
    pub(crate) constraint_rounds: u32,
    pub(crate) stopped: bool,
    pub(crate) outcome: Option<Outcome>,
    pub(crate) buffer_failed: bool,
}

impl Dispatch<WlRegistry, GlobalListContents> for Capturing {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlOutput, ()> for Capturing {
    fn event(
        state: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            state.output_names.insert(output.id(), name);
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Capturing {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        match event {
            Event::BufferSize { width, height } => state.collecting.size = Some((width, height)),
            Event::ShmFormat { format } => state.collecting.shm_formats.push(shm_fourcc(format)),
            Event::DmabufDevice { device } => {
                state.collecting.dmabuf_device = device
                    .get(..MODIFIER_BYTES)
                    .and_then(|bytes| bytes.try_into().ok())
                    .map(u64::from_ne_bytes);
            }
            Event::DmabufFormat { format, modifiers } => {
                let modifiers = modifiers
                    .chunks_exact(MODIFIER_BYTES)
                    .filter_map(|bytes| bytes.try_into().ok())
                    .map(u64::from_ne_bytes)
                    .collect();
                state.collecting.dmabuf_formats.push((format, modifiers));
            }
            Event::Done => {
                state.constraints = Some(std::mem::take(&mut state.collecting));
                state.constraint_rounds += 1;
            }
            Event::Stopped => state.stopped = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for Capturing {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        use ext_image_copy_capture_frame_v1::FailureReason;
        match event {
            Event::Ready => state.outcome = Some(Outcome::Ready),
            Event::Failed { reason } => {
                let failure = match reason {
                    WEnum::Value(FailureReason::BufferConstraints) => Failure::BufferConstraints,
                    WEnum::Value(FailureReason::Stopped) => Failure::Stopped,
                    _ => Failure::Unknown,
                };
                state.outcome = Some(Outcome::Failed(failure));
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwpLinuxBufferParamsV1, ()> for Capturing {
    fn event(
        state: &mut Self,
        _: &ZwpLinuxBufferParamsV1,
        event: zwp_linux_buffer_params_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_linux_buffer_params_v1::Event::Failed = event {
            state.buffer_failed = true;
        }
    }
}

delegate_noop!(Capturing: ignore WlShm);
delegate_noop!(Capturing: WlShmPool);
delegate_noop!(Capturing: ignore WlBuffer);
delegate_noop!(Capturing: ignore WlSeat);
delegate_noop!(Capturing: ignore ZwpLinuxDmabufV1);
delegate_noop!(Capturing: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(Capturing: ExtImageCaptureSourceV1);
delegate_noop!(Capturing: ExtImageCopyCaptureManagerV1);
delegate_noop!(Capturing: ZwlrVirtualPointerManagerV1);
delegate_noop!(Capturing: ZwlrVirtualPointerV1);

fn shm_fourcc(format: WEnum<wl_shm::Format>) -> u32 {
    match format {
        WEnum::Value(wl_shm::Format::Argb8888) => ARGB8888,
        WEnum::Value(wl_shm::Format::Xrgb8888) => XRGB8888,
        WEnum::Value(other) => other.into(),
        WEnum::Unknown(code) => code,
    }
}

#[must_use]
pub(crate) fn shm_format(fourcc: u32) -> wl_shm::Format {
    match fourcc {
        ARGB8888 => wl_shm::Format::Argb8888,
        XRGB8888 => wl_shm::Format::Xrgb8888,
        other => wl_shm::Format::try_from(other).unwrap_or(wl_shm::Format::Xrgb8888),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::pictures::XBGR8888;

    #[test]
    fn shm_formats_turn_into_drm_codes_and_back() {
        assert_eq!(shm_fourcc(WEnum::Value(wl_shm::Format::Xrgb8888)), XRGB8888);
        assert_eq!(shm_fourcc(WEnum::Value(wl_shm::Format::Xbgr8888)), XBGR8888);
        assert_eq!(shm_format(XRGB8888), wl_shm::Format::Xrgb8888);
        assert_eq!(shm_format(XBGR8888), wl_shm::Format::Xbgr8888);
    }
}
