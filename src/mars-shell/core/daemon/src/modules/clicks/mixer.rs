use std::sync::Arc;
use std::time::Duration;

use super::sample::CHANNELS;
use super::sample::RATE_HZ;

const REST_AFTER: Duration = Duration::from_secs(2);
const MILLIS_PER_SECOND: u128 = 1000;
const GAIN_VARIATION: f64 = 0.1;
const RATE_VARIATION: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Tone {
    pub gain: f64,
    pub rate: f64,
}

impl Tone {
    #[must_use]
    pub(super) fn varied(gain: f64) -> Tone {
        Tone {
            gain: gain * (1.0 + GAIN_VARIATION * spread()),
            rate: 1.0 + RATE_VARIATION * spread(),
        }
    }
}

fn spread() -> f64 {
    2.0 * fastrand::f64() - 1.0
}

struct Voice {
    pcm: Arc<[i16]>,
    frame: usize,
    between: f64,
    tone: Tone,
}

impl Voice {
    fn frames(&self) -> usize {
        self.pcm.len() / CHANNELS
    }

    fn sample(&self, frame: usize, channel: usize) -> f64 {
        self.pcm
            .get(frame * CHANNELS + channel)
            .map_or(0.0, |sample| f64::from(*sample))
    }

    fn add_into(&mut self, sums: &mut [f64]) {
        for frame_sums in sums.chunks_exact_mut(CHANNELS) {
            if self.is_done() {
                return;
            }
            for (channel, sum) in frame_sums.iter_mut().enumerate() {
                let here = self.sample(self.frame, channel);
                let next = self.sample(self.frame + 1, channel);
                *sum += (here + (next - here) * self.between) * self.tone.gain;
            }
            self.advance();
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "floored, and a step is a positive rate near one frame"
    )]
    fn advance(&mut self) {
        let position = self.between + self.tone.rate;
        let whole = position.floor();
        self.frame += whole as usize;
        self.between = position - whole;
    }

    fn is_done(&self) -> bool {
        self.frame >= self.frames()
    }
}

pub(super) struct Mixer {
    voices: Vec<Voice>,
    sums: Vec<f64>,
    frames_since_press: usize,
    rest_after_frames: usize,
}

impl Mixer {
    #[must_use]
    pub(super) fn new() -> Mixer {
        let rest_after_frames = u128::from(RATE_HZ) * REST_AFTER.as_millis() / MILLIS_PER_SECOND;
        Mixer {
            voices: Vec::new(),
            sums: Vec::new(),
            frames_since_press: 0,
            rest_after_frames: usize::try_from(rest_after_frames)
                .expect("two seconds of frames fit in usize"),
        }
    }

    pub(super) fn press(&mut self, pcm: &Arc<[i16]>, tone: Tone) {
        self.voices.push(Voice {
            pcm: Arc::clone(pcm),
            frame: 0,
            between: 0.0,
            tone,
        });
        self.frames_since_press = 0;
    }

    pub(super) fn fill(&mut self, period: &mut [i16]) {
        self.sums.clear();
        self.sums.resize(period.len(), 0.0);
        for voice in &mut self.voices {
            voice.add_into(&mut self.sums);
        }
        self.voices.retain(|voice| !voice.is_done());
        for (out, sum) in period.iter_mut().zip(&self.sums) {
            *out = to_sample(*sum);
        }
        self.frames_since_press += period.len() / CHANNELS;
    }

    #[must_use]
    pub(super) fn is_silent(&self) -> bool {
        self.voices.is_empty()
    }

    #[must_use]
    pub(super) fn may_rest(&self) -> bool {
        self.is_silent() && self.frames_since_press >= self.rest_after_frames
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "rounded and clamped to i16's range first"
)]
fn to_sample(sum: f64) -> i16 {
    sum.round().clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD_FRAMES: usize = 240;

    fn period() -> Vec<i16> {
        vec![0; PERIOD_FRAMES * CHANNELS]
    }

    fn sound(level: i16, frames: usize) -> Arc<[i16]> {
        vec![level; frames * CHANNELS].into()
    }

    fn at(gain: f64) -> Tone {
        Tone { gain, rate: 1.0 }
    }

    fn ramp(frames: usize) -> Arc<[i16]> {
        (0..frames)
            .flat_map(|frame| {
                let level = i16::try_from(frame * 100).unwrap();
                [level, -level]
            })
            .collect()
    }

    #[test]
    fn overlapping_presses_add_up() {
        let mut mixer = Mixer::new();
        let mut out = period();
        mixer.press(&sound(1000, PERIOD_FRAMES * 2), at(1.0));
        mixer.fill(&mut out);
        mixer.press(&sound(500, PERIOD_FRAMES), at(0.5));
        mixer.fill(&mut out);
        assert!(out.iter().all(|&sample| sample == 1250));
        mixer.fill(&mut out);
        assert!(out.iter().all(|&sample| sample == 0));
    }

    #[test]
    fn a_sound_shorter_than_a_period_is_followed_by_silence() {
        let mut mixer = Mixer::new();
        let mut out = period();
        mixer.press(&sound(800, 10), at(1.0));
        mixer.fill(&mut out);
        assert!(out[..10 * CHANNELS].iter().all(|&sample| sample == 800));
        assert!(out[10 * CHANNELS..].iter().all(|&sample| sample == 0));
    }

    #[test]
    fn loud_overlaps_clip_instead_of_wrapping() {
        let mut mixer = Mixer::new();
        let mut out = period();
        mixer.press(&sound(i16::MAX, PERIOD_FRAMES), at(1.0));
        mixer.press(&sound(i16::MAX, PERIOD_FRAMES), at(1.0));
        mixer.fill(&mut out);
        assert!(out.iter().all(|&sample| sample == i16::MAX));
    }

    #[test]
    fn a_faster_rate_reads_between_the_frames_and_ends_sooner() {
        let mut mixer = Mixer::new();
        let mut out = period();
        mixer.press(
            &ramp(40),
            Tone {
                gain: 1.0,
                rate: 1.5,
            },
        );
        mixer.fill(&mut out);
        let left: Vec<i16> = out.chunks_exact(CHANNELS).map(|frame| frame[0]).collect();
        assert_eq!(left[..4], [0, 150, 300, 450]);
        assert_eq!(out[1], 0);
        assert_eq!(out[3], -150, "each channel is read on its own");
        assert_eq!(left[26], 3900);
        assert!(left[27..].iter().all(|&sample| sample == 0), "{left:?}");
    }

    #[test]
    fn a_slower_rate_stretches_the_sound() {
        let mut mixer = Mixer::new();
        let mut out = period();
        mixer.press(
            &ramp(10),
            Tone {
                gain: 1.0,
                rate: 0.5,
            },
        );
        mixer.fill(&mut out);
        let left: Vec<i16> = out.chunks_exact(CHANNELS).map(|frame| frame[0]).collect();
        assert_eq!(left[..5], [0, 50, 100, 150, 200]);
        assert_eq!(left[19], 450, "the last frame fades towards silence");
        assert!(left[20..].iter().all(|&sample| sample == 0));
    }

    #[test]
    fn a_varied_tone_stays_within_ten_percent_gain_and_two_percent_rate() {
        for _ in 0..1000 {
            let tone = Tone::varied(0.5);
            assert!((0.45..=0.55).contains(&tone.gain), "{tone:?}");
            assert!((0.98..=1.02).contains(&tone.rate), "{tone:?}");
        }
    }

    fn periods_until_resting(mixer: &mut Mixer) -> usize {
        let mut out = period();
        let mut periods = 0;
        while !mixer.may_rest() {
            mixer.fill(&mut out);
            periods += 1;
        }
        periods
    }

    #[test]
    fn rests_two_seconds_after_the_last_press() {
        let periods_in_two_seconds = 2 * 48_000 / PERIOD_FRAMES;
        let mut mixer = Mixer::new();
        let mut out = period();
        mixer.press(&sound(100, PERIOD_FRAMES), at(1.0));
        for _ in 0..periods_in_two_seconds / 2 {
            mixer.fill(&mut out);
        }
        assert!(!mixer.may_rest());
        mixer.press(&sound(100, PERIOD_FRAMES), at(1.0));
        assert_eq!(periods_until_resting(&mut mixer), periods_in_two_seconds);
    }

    #[test]
    fn keeps_playing_while_a_sound_rings_past_the_rest_time() {
        let mut mixer = Mixer::new();
        let ring_frames = 3 * 48_000;
        mixer.press(&sound(100, ring_frames), at(1.0));
        assert_eq!(
            periods_until_resting(&mut mixer),
            ring_frames / PERIOD_FRAMES
        );
    }
}
