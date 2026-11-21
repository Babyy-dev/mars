use std::time::Duration;
use std::time::Instant;

use crate::record::FrameHeader;
use crate::stream::encoder::Encoded;

pub const MOST_FRAMES_IN_FLIGHT: u32 = 4;
pub const KEYFRAME_EVERY: Duration = Duration::from_secs(3);
pub const ACK_STALL: Duration = Duration::from_secs(2);
const MOST_IN_ENCODER: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Capture,
    Encode { slot: usize, keyframe: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dropped {
    NoRoom,
    WaitingForKeyframe,
    LinkFull,
}

#[derive(Debug)]
pub struct Pump {
    stream: u32,
    width: u16,
    height: u16,
    sent: u32,
    acked: u32,
    heard_at: Instant,
    shown: bool,
    want_keyframe: bool,
    keyframe_at: Option<Instant>,
    capturing: bool,
    in_encoder: u32,
    last_slot: Option<usize>,
}

impl Pump {
    #[must_use]
    pub fn new(stream: u32, width: u16, height: u16, shown: bool, now: Instant) -> Self {
        Pump {
            stream,
            width,
            height,
            sent: 0,
            acked: 0,
            heard_at: now,
            shown,
            want_keyframe: true,
            keyframe_at: None,
            capturing: false,
            in_encoder: 0,
            last_slot: None,
        }
    }

    #[must_use]
    pub fn stream(&self) -> u32 {
        self.stream
    }

    #[must_use]
    pub fn last_slot(&self) -> Option<usize> {
        self.last_slot
    }

    pub fn ready(&mut self, now: Instant) {
        self.shown = true;
        self.acked = self.sent;
        self.heard_at = now;
        self.want_keyframe = true;
    }

    pub fn acked(&mut self, stream: u32, frame: u32, now: Instant) {
        if stream != self.stream || frame > self.sent || frame <= self.acked {
            return;
        }
        self.acked = frame;
        self.heard_at = now;
    }

    fn room(&self) -> bool {
        self.shown && self.sent - self.acked < MOST_FRAMES_IN_FLIGHT
    }

    pub fn next(&mut self, now: Instant) -> Option<Ask> {
        if !self.shown {
            return None;
        }
        if self.sent > self.acked && now.duration_since(self.heard_at) >= ACK_STALL {
            log::info!("no acknowledgement for {ACK_STALL:?}: sending a full picture again");
            self.ready(now);
        }
        if !self.room() {
            return None;
        }
        if self.want_keyframe
            && self.in_encoder == 0
            && let Some(slot) = self.last_slot
        {
            self.in_encoder += 1;
            return Some(Ask::Encode {
                slot,
                keyframe: true,
            });
        }
        if self.capturing || self.in_encoder >= MOST_IN_ENCODER {
            return None;
        }
        self.capturing = true;
        Some(Ask::Capture)
    }

    pub fn capture_abandoned(&mut self) {
        self.capturing = false;
    }

    pub fn captured(&mut self, slot: usize, now: Instant) -> Ask {
        self.capturing = false;
        self.last_slot = Some(slot);
        self.in_encoder += 1;
        let due = self
            .keyframe_at
            .is_none_or(|at| now.duration_since(at) >= KEYFRAME_EVERY);
        Ask::Encode {
            slot,
            keyframe: self.want_keyframe || due,
        }
    }

    pub fn encoded(
        &mut self,
        frame: &Encoded,
        now: Instant,
        send: impl FnOnce(Vec<u8>) -> bool,
    ) -> Result<u32, Dropped> {
        self.in_encoder = self.in_encoder.saturating_sub(1);
        if !self.room() {
            self.want_keyframe = true;
            return Err(Dropped::NoRoom);
        }
        if self.want_keyframe && !frame.keyframe {
            return Err(Dropped::WaitingForKeyframe);
        }
        let header = FrameHeader {
            keyframe: frame.keyframe,
            stream: self.stream,
            frame: self.sent + 1,
            width: self.width,
            height: self.height,
            captured_us: frame.captured_us,
        };
        if !send(header.message(&frame.access_unit)) {
            self.want_keyframe = true;
            return Err(Dropped::LinkFull);
        }
        self.sent += 1;
        if frame.keyframe {
            self.want_keyframe = false;
            self.keyframe_at = Some(now);
        }
        Ok(self.sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::FrameHeader;

    fn frame(keyframe: bool) -> Encoded {
        Encoded {
            keyframe,
            captured_us: 5,
            access_unit: vec![0, 0, 0, 1, 0x65],
        }
    }

    fn shown_pump(now: Instant) -> Pump {
        Pump::new(3, 2800, 1752, true, now)
    }

    fn sent_frame(pump: &mut Pump, keyframe: bool, now: Instant) -> u32 {
        let slot = match pump.next(now) {
            Some(Ask::Capture) => 0,
            other => panic!("expected a capture, got {other:?}"),
        };
        let Ask::Encode {
            keyframe: asked, ..
        } = pump.captured(slot, now)
        else {
            panic!("a capture is encoded");
        };
        assert_eq!(asked, keyframe);
        pump.encoded(&frame(keyframe), now, |_| true).expect("sent")
    }

    #[test]
    fn nothing_is_captured_until_the_device_shows_the_viewer() {
        let now = Instant::now();
        let mut pump = Pump::new(1, 100, 100, false, now);
        assert_eq!(pump.next(now), None);
        pump.ready(now);
        assert_eq!(pump.next(now), Some(Ask::Capture));
    }

    #[test]
    fn the_first_frame_is_a_keyframe_and_the_header_carries_the_stream() {
        let now = Instant::now();
        let mut pump = shown_pump(now);
        assert_eq!(pump.next(now), Some(Ask::Capture));
        assert_eq!(
            pump.captured(2, now),
            Ask::Encode {
                slot: 2,
                keyframe: true
            }
        );
        let mut message = Vec::new();
        let number = pump
            .encoded(&frame(true), now, |sent| {
                message = sent;
                true
            })
            .expect("sent");
        let (header, access_unit) = FrameHeader::read(&message).expect("a frame");
        assert_eq!((header.stream, header.frame, number), (3, 1, 1));
        assert!(header.keyframe);
        assert_eq!((header.width, header.height), (2800, 1752));
        assert_eq!(access_unit, &[0, 0, 0, 1, 0x65]);
    }

    #[test]
    fn at_most_a_few_frames_wait_for_acknowledgement() {
        let now = Instant::now();
        let mut pump = shown_pump(now);
        sent_frame(&mut pump, true, now);
        for _ in 1..MOST_FRAMES_IN_FLIGHT {
            sent_frame(&mut pump, false, now);
        }
        assert_eq!(pump.next(now), None);
        pump.acked(3, 2, now);
        assert_eq!(pump.next(now), Some(Ask::Capture));
    }

    #[test]
    fn acknowledgements_of_another_stream_or_unsent_frames_are_ignored() {
        let now = Instant::now();
        let mut pump = shown_pump(now);
        sent_frame(&mut pump, true, now);
        pump.acked(2, 1, now);
        pump.acked(3, 9, now);
        assert_eq!(pump.acked, 0);
        pump.acked(3, 1, now);
        assert_eq!(pump.acked, 1);
    }

    #[test]
    fn a_full_link_drops_the_frame_and_the_last_picture_is_sent_again_whole() {
        let now = Instant::now();
        let mut pump = shown_pump(now);
        sent_frame(&mut pump, true, now);
        assert_eq!(pump.next(now), Some(Ask::Capture));
        pump.captured(1, now);
        assert_eq!(
            pump.encoded(&frame(false), now, |_| false),
            Err(Dropped::LinkFull)
        );
        assert_eq!(
            pump.next(now),
            Some(Ask::Encode {
                slot: 1,
                keyframe: true
            })
        );
        assert_eq!(
            pump.encoded(&frame(false), now, |_| true),
            Err(Dropped::WaitingForKeyframe)
        );
        assert_eq!(pump.encoded(&frame(true), now, |_| true), Ok(2));
    }

    #[test]
    fn a_frame_finished_after_the_window_closed_is_dropped_not_queued() {
        let now = Instant::now();
        let mut pump = shown_pump(now);
        sent_frame(&mut pump, true, now);
        for _ in 2..MOST_FRAMES_IN_FLIGHT {
            sent_frame(&mut pump, false, now);
        }
        assert_eq!(pump.next(now), Some(Ask::Capture));
        pump.captured(0, now);
        sent_frame_without_asking(&mut pump, now);
        assert_eq!(
            pump.encoded(&frame(false), now, |_| true),
            Err(Dropped::NoRoom)
        );
        pump.acked(3, MOST_FRAMES_IN_FLIGHT, now);
        assert_eq!(
            pump.next(now),
            Some(Ask::Encode {
                slot: 0,
                keyframe: true
            })
        );
    }

    fn sent_frame_without_asking(pump: &mut Pump, now: Instant) {
        pump.in_encoder += 1;
        pump.encoded(&frame(false), now, |_| true).expect("sent");
    }

    #[test]
    fn ready_again_forgets_frames_in_flight_and_repaints() {
        let now = Instant::now();
        let mut pump = shown_pump(now);
        sent_frame(&mut pump, true, now);
        sent_frame(&mut pump, false, now);
        pump.ready(now);
        assert_eq!(
            pump.next(now),
            Some(Ask::Encode {
                slot: 0,
                keyframe: true
            })
        );
    }

    #[test]
    fn a_silent_device_gets_a_full_picture_after_the_stall() {
        let now = Instant::now();
        let mut pump = shown_pump(now);
        sent_frame(&mut pump, true, now);
        for _ in 1..MOST_FRAMES_IN_FLIGHT {
            sent_frame(&mut pump, false, now);
        }
        assert_eq!(pump.next(now + ACK_STALL / 2), None);
        assert!(matches!(
            pump.next(now + ACK_STALL),
            Some(Ask::Encode { keyframe: true, .. })
        ));
    }

    #[test]
    fn keyframes_come_every_few_seconds_while_the_screen_changes() {
        let now = Instant::now();
        let mut pump = shown_pump(now);
        sent_frame(&mut pump, true, now);
        pump.acked(3, 1, now);
        sent_frame(&mut pump, false, now + KEYFRAME_EVERY / 2);
        pump.acked(3, 2, now + KEYFRAME_EVERY / 2);
        sent_frame(&mut pump, true, now + KEYFRAME_EVERY);
    }
}
