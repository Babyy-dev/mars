use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Knob {
    Exposure,
    Shadows,
    Warmth,
    Saturation,
    Contrast,
    Brightness,
    Skin,
    Denoise,
    Sharpness,
}

pub(super) const KNOB_COUNT: usize = 9;
pub(super) const STEP: i64 = 1;
pub(super) const FPS_CHOICES: [i64; 3] = [30, 24, 15];
pub(super) const DEFAULT_FPS: i64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Range {
    pub min: i64,
    pub max: i64,
    pub neutral: i64,
}

impl Knob {
    pub(super) const ALL: [Knob; KNOB_COUNT] = [
        Knob::Exposure,
        Knob::Shadows,
        Knob::Warmth,
        Knob::Saturation,
        Knob::Contrast,
        Knob::Brightness,
        Knob::Skin,
        Knob::Denoise,
        Knob::Sharpness,
    ];

    #[must_use]
    pub(super) fn key(self) -> &'static str {
        match self {
            Knob::Exposure => "exposure",
            Knob::Shadows => "shadows",
            Knob::Warmth => "warmth",
            Knob::Saturation => "saturation",
            Knob::Contrast => "contrast",
            Knob::Brightness => "brightness",
            Knob::Skin => "skin",
            Knob::Denoise => "denoise",
            Knob::Sharpness => "sharpness",
        }
    }

    #[must_use]
    pub(super) fn range(self) -> Range {
        let (min, max, neutral) = match self {
            Knob::Exposure => (-3, 3, 0),
            Knob::Shadows | Knob::Warmth | Knob::Sharpness => (-100, 100, 0),
            Knob::Saturation => (0, 200, 100),
            Knob::Contrast => (50, 150, 100),
            Knob::Brightness => (-50, 50, 0),
            Knob::Skin | Knob::Denoise => (0, 100, 0),
        };
        Range { min, max, neutral }
    }

    #[must_use]
    pub(super) fn named(key: &str) -> Option<Knob> {
        Knob::ALL.into_iter().find(|knob| knob.key() == key)
    }

    #[must_use]
    pub(super) fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub(super) fn clamped(self, value: i64) -> i64 {
        let range = self.range();
        value.clamp(range.min, range.max)
    }
}

#[must_use]
pub(super) fn ranges_json() -> Value {
    let ranges: Map<String, Value> = Knob::ALL
        .into_iter()
        .map(|knob| {
            let range = knob.range();
            let limits = json!({
                "min": range.min,
                "max": range.max,
                "neutral": range.neutral,
                "step": STEP,
            });
            (knob.key().to_string(), limits)
        })
        .collect();
    Value::Object(ranges)
}
