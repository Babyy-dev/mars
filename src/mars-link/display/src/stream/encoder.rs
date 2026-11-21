use std::collections::VecDeque;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::mpsc;

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;

const KILOBITS_PER_SECOND: u32 = 20_000;
const TARGET_PERCENT: u32 = 60;
const GOP_FRAMES: u32 = 1_024;
const FASTEST_TARGET_USAGE: u32 = 7;
const NANOS_PER_MICRO: u64 = 1_000;
const SOURCE: &str = "appsrc name=frames is-live=true format=time do-timestamp=false";
const ON_THE_GPU: &str = "vapostproc ! video/x-raw(memory:VAMemory),format=NV12";
const ON_THE_CPU: &str = "videoconvert n-threads=4 ! video/x-raw,format=NV12";
const ENCODING: &str = "vah264enc name=encoder \
    ! video/x-h264,profile=high,stream-format=byte-stream,alignment=au \
    ! appsink name=encoded sync=false emit-signals=false";

#[derive(Debug, thiserror::Error)]
pub enum EncoderError {
    #[error("GStreamer: {0}")]
    Gstreamer(String),
    #[error("the encoder stopped: {0}")]
    Stopped(String),
}

impl From<gst::glib::Error> for EncoderError {
    fn from(error: gst::glib::Error) -> Self {
        EncoderError::Gstreamer(error.to_string())
    }
}

impl From<gst::glib::BoolError> for EncoderError {
    fn from(error: gst::glib::BoolError) -> Self {
        EncoderError::Gstreamer(error.to_string())
    }
}

impl From<gst::StateChangeError> for EncoderError {
    fn from(error: gst::StateChangeError) -> Self {
        EncoderError::Gstreamer(error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    Memory { format: gst_video::VideoFormat },
    DmaBuf { drm_format: String },
}

impl Picture {
    fn pipeline(&self) -> String {
        let conversion = match self {
            Picture::Memory { .. } => ON_THE_CPU,
            Picture::DmaBuf { .. } => ON_THE_GPU,
        };
        format!("{SOURCE} ! {conversion} ! {ENCODING}")
    }

    fn caps(&self, width: u32, height: u32) -> Result<gst::Caps, EncoderError> {
        let text = match self {
            Picture::Memory { format } => format!(
                "video/x-raw,format={},width={width},height={height},framerate=0/1",
                format.to_str()
            ),
            Picture::DmaBuf { drm_format } => format!(
                "video/x-raw(memory:DMABuf),format=DMA_DRM,drm-format={drm_format},width={width},height={height},framerate=0/1"
            ),
        };
        Ok(gst::Caps::from_str(&text)?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    pub keyframe: bool,
    pub captured_us: u64,
    pub access_unit: Vec<u8>,
}

type Pushed = Arc<Mutex<VecDeque<u64>>>;

pub struct Encoder {
    pipeline: gst::Pipeline,
    frames: gst_app::AppSrc,
    encoded: mpsc::Receiver<Encoded>,
    pushed: Pushed,
}

impl Encoder {
    pub fn new(
        picture: &Picture,
        width: u32,
        height: u32,
        woken: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, EncoderError> {
        gst::init()?;
        let pipeline = gst::parse::launch(&picture.pipeline())?
            .downcast::<gst::Pipeline>()
            .map_err(|_| EncoderError::Gstreamer("not a pipeline".to_owned()))?;
        let frames = element(&pipeline, "frames")?
            .downcast::<gst_app::AppSrc>()
            .map_err(|_| EncoderError::Gstreamer("frames is not an appsrc".to_owned()))?;
        frames.set_caps(Some(&picture.caps(width, height)?));
        tune(&element(&pipeline, "encoder")?);
        let sink = element(&pipeline, "encoded")?
            .downcast::<gst_app::AppSink>()
            .map_err(|_| EncoderError::Gstreamer("encoded is not an appsink".to_owned()))?;
        let (told, encoded) = mpsc::channel();
        let pushed = Pushed::default();
        let captured = Arc::clone(&pushed);
        sink.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |sink| {
                    let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    let captured_us = captured
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .pop_front()
                        .unwrap_or_default();
                    if let Some(frame) = sample
                        .buffer()
                        .and_then(|buffer| encoded_frame(buffer, captured_us))
                    {
                        told.send(frame).map_err(|_| gst::FlowError::Flushing)?;
                        woken();
                    }
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
        pipeline.set_state(gst::State::Playing)?;
        Ok(Encoder {
            pipeline,
            frames,
            encoded,
            pushed,
        })
    }

    pub fn encode(
        &self,
        mut buffer: gst::Buffer,
        captured_us: u64,
        keyframe: bool,
    ) -> Result<(), EncoderError> {
        self.check()?;
        if keyframe {
            let event = gst_video::DownstreamForceKeyUnitEvent::builder()
                .all_headers(true)
                .build();
            self.frames.send_event(event);
        }
        let pts = gst::ClockTime::from_nseconds(captured_us.saturating_mul(NANOS_PER_MICRO));
        buffer.make_mut().set_pts(pts);
        self.pushed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(captured_us);
        self.frames
            .push_buffer(buffer)
            .map_err(|flow| EncoderError::Stopped(format!("{flow:?}")))?;
        Ok(())
    }

    pub fn take(&self) -> Result<Option<Encoded>, EncoderError> {
        self.check()?;
        Ok(self.encoded.try_recv().ok())
    }

    fn check(&self) -> Result<(), EncoderError> {
        let Some(bus) = self.pipeline.bus() else {
            return Ok(());
        };
        match bus.pop_filtered(&[gst::MessageType::Error]) {
            Some(message) => match message.view() {
                gst::MessageView::Error(error) => {
                    Err(EncoderError::Stopped(error.error().to_string()))
                }
                _ => Ok(()),
            },
            None => Ok(()),
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        self.pipeline.set_state(gst::State::Null).ok();
    }
}

#[must_use]
pub fn importable_modifiers(drm_fourcc: &str) -> Vec<u64> {
    let Ok(caps) = postproc_sink_caps() else {
        return Vec::new();
    };
    caps.iter()
        .filter_map(|structure| structure.get::<gst::List>("drm-format").ok())
        .flat_map(|formats| {
            formats
                .iter()
                .filter_map(|format| format.get::<String>().ok())
                .collect::<Vec<_>>()
        })
        .filter_map(|format| {
            let (fourcc, modifier) = format.split_once(':')?;
            (fourcc == drm_fourcc).then_some(())?;
            u64::from_str_radix(modifier.trim_start_matches("0x"), 16).ok()
        })
        .collect()
}

fn postproc_sink_caps() -> Result<gst::Caps, EncoderError> {
    gst::init()?;
    let postproc = gst::ElementFactory::make("vapostproc").build()?;
    postproc.set_state(gst::State::Ready)?;
    let caps = postproc
        .static_pad("sink")
        .map(|pad| pad.query_caps(None))
        .ok_or_else(|| EncoderError::Gstreamer("vapostproc has no sink".to_owned()));
    postproc.set_state(gst::State::Null).ok();
    caps
}

fn element(pipeline: &gst::Pipeline, name: &str) -> Result<gst::Element, EncoderError> {
    pipeline
        .by_name(name)
        .ok_or_else(|| EncoderError::Gstreamer(format!("no {name} in the pipeline")))
}

fn tune(encoder: &gst::Element) {
    encoder.set_property_from_str("rate-control", "vbr");
    encoder.set_property("bitrate", KILOBITS_PER_SECOND);
    encoder.set_property("target-percentage", TARGET_PERCENT);
    encoder.set_property("key-int-max", GOP_FRAMES);
    encoder.set_property("b-frames", 0_u32);
    encoder.set_property("ref-frames", 1_u32);
    encoder.set_property("target-usage", FASTEST_TARGET_USAGE);
    encoder.set_property("aud", false);
}

fn encoded_frame(buffer: &gst::BufferRef, captured_us: u64) -> Option<Encoded> {
    let map = buffer.map_readable().ok()?;
    Some(Encoded {
        keyframe: !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT),
        captured_us,
        access_unit: map.as_slice().to_vec(),
    })
}
