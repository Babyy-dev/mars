use std::path::Path;
use std::process::Command;
use std::time::Duration;
use std::time::Instant;

use gstreamer as gst;
use gstreamer_video as gst_video;
use mars_link_display::stream::encoder::Encoded;
use mars_link_display::stream::encoder::Encoder;
use mars_link_display::stream::encoder::Picture;

const WIDTH: u32 = 2800;
const HEIGHT: u32 = 1752;
const FRAMES: u32 = 40;
const FORCED_KEYFRAME: u32 = 20;
const OUTPUT_LIMIT: Duration = Duration::from_secs(2);
const NAL_SPS: u8 = 7;
const NAL_PPS: u8 = 8;
const NAL_IDR: u8 = 5;
const NAL_AUD: u8 = 9;

fn nal_types(access_unit: &[u8]) -> Vec<u8> {
    access_unit
        .windows(4)
        .filter(|window| window[..3] == [0, 0, 1])
        .map(|window| window[3] & 0x1f)
        .collect()
}

fn picture(index: u32) -> gst::Buffer {
    let mut bytes = vec![0_u8; (WIDTH * HEIGHT * 4) as usize];
    let square_x = (index * 40) % (WIDTH - 200);
    for y in 300..500 {
        for x in square_x..square_x + 200 {
            let at = ((y * WIDTH + x) * 4) as usize;
            bytes[at..at + 4].copy_from_slice(&[255, 255, 255, 0]);
        }
    }
    gst::Buffer::from_mut_slice(bytes)
}

fn wait_for(encoder: &Encoder) -> Encoded {
    let started = Instant::now();
    loop {
        if let Some(frame) = encoder.take().expect("encoder runs") {
            return frame;
        }
        assert!(started.elapsed() < OUTPUT_LIMIT, "no frame came out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[ignore = "needs the VA-API encoder (run by hand on the laptop)"]
fn frames_from_memory_come_out_as_decodable_low_latency_h264() {
    let picture_kind = Picture::Memory {
        format: gst_video::VideoFormat::Bgrx,
    };
    let encoder = Encoder::new(&picture_kind, WIDTH, HEIGHT, || {}).expect("an encoder");
    let mut stream = Vec::new();
    let mut took = Vec::new();
    for index in 0..FRAMES {
        let made = picture(index);
        let pushed = Instant::now();
        let keyframe = index == 0 || index == FORCED_KEYFRAME;
        encoder
            .encode(made, u64::from(index + 1) * 16_667, keyframe)
            .expect("pushed");
        let frame = wait_for(&encoder);
        took.push(pushed.elapsed().as_millis());
        let types = nal_types(&frame.access_unit);
        assert!(!types.contains(&NAL_AUD), "frame {index}: {types:?}");
        assert_eq!(frame.keyframe, keyframe, "frame {index}: {types:?}");
        if keyframe {
            for wanted in [NAL_SPS, NAL_PPS, NAL_IDR] {
                assert!(types.contains(&wanted), "frame {index}: {types:?}");
            }
        }
        assert_eq!(frame.captured_us, u64::from(index + 1) * 16_667);
        stream.extend_from_slice(&frame.access_unit);
    }
    let slowest_after_first = took.iter().skip(1).max().copied().unwrap_or_default();
    assert!(slowest_after_first < 60, "push to output, ms: {took:?}");
    let file = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("mars-link-encoder-{}.h264", std::process::id()));
    std::fs::write(&file, &stream).expect("written");
    let counted = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"])
        .arg(&file)
        .output()
        .expect("ffprobe runs");
    std::fs::remove_file(&file).ok();
    let decoded = String::from_utf8_lossy(&counted.stdout).trim().to_owned();
    assert_eq!(decoded, FRAMES.to_string());
}
