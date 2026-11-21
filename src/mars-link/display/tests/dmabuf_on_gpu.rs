use std::path::Path;
use std::time::Duration;
use std::time::Instant;

use mars_link_display::stream::encoder::Encoder;
use mars_link_display::stream::encoder::Picture;
use mars_link_display::stream::encoder::importable_modifiers;
use mars_link_display::stream::pictures::GbmAllocator;
use mars_link_display::stream::pictures::Pixels;
use mars_link_display::stream::pictures::Slot;
use mars_link_display::stream::pictures::XRGB8888;

const WIDTH: u32 = 2800;
const HEIGHT: u32 = 1752;
const FRAMES: u32 = 30;
const OUTPUT_LIMIT: Duration = Duration::from_secs(2);
const RENDER_NODE: &str = "/dev/dri/renderD128";

fn encode_all(slot: &Slot) -> Vec<u128> {
    let drm_format = match &slot.pixels {
        Pixels::Gpu(picture) => picture.drm_format().expect("an RGB format"),
        Pixels::Shared(_) => unreachable!(),
    };
    let opening = Instant::now();
    let encoder =
        Encoder::new(&Picture::DmaBuf { drm_format }, WIDTH, HEIGHT, || {}).expect("an encoder");
    let opened = opening.elapsed();
    assert!(
        opened < Duration::from_secs(2),
        "the encoder took {opened:?} to open"
    );
    let mut took = Vec::new();
    for index in 0..FRAMES {
        assert!(
            !slot.busy(),
            "frame {index}: the slot is still in the encoder"
        );
        let pushed = Instant::now();
        let buffer = slot.gst_buffer().expect("a buffer");
        assert!(slot.busy());
        encoder
            .encode(buffer, u64::from(index) + 1, index == 0)
            .expect("pushed");
        loop {
            if let Some(frame) = encoder.take().expect("encoder runs") {
                assert_eq!(frame.keyframe, index == 0);
                break;
            }
            assert!(pushed.elapsed() < OUTPUT_LIMIT, "no frame came out");
            std::thread::sleep(Duration::from_micros(200));
        }
        took.push(pushed.elapsed().as_millis());
        let released = Instant::now();
        while slot.busy() && released.elapsed() < OUTPUT_LIMIT {
            std::thread::sleep(Duration::from_micros(200));
        }
    }
    took
}

#[test]
#[ignore = "needs the VA-API encoder and a GPU (run by hand on the laptop)"]
fn gpu_buffers_reach_the_encoder_without_a_copy() {
    let modifiers = importable_modifiers("AR24");
    assert!(!modifiers.is_empty());
    let allocator = GbmAllocator::open(Path::new(RENDER_NODE)).expect("the render node");
    let picture = allocator
        .allocate(WIDTH, HEIGHT, XRGB8888, &modifiers)
        .expect("a buffer the encoder imports");
    assert!(modifiers.contains(&picture.modifier));
    let slot = Slot::gpu(picture).expect("a slot");
    let took = encode_all(&slot);
    let slowest = took.iter().skip(1).max().copied().unwrap_or_default();
    assert!(
        slowest < 25,
        "push to output, ms: {took:?} modifiers {modifiers:x?}"
    );
}
