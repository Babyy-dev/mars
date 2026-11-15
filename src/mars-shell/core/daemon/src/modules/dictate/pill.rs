use std::time::Duration;

use serde_json::{Value, json};

use crate::util::py;

pub(super) const DONE_STAYS: Duration = Duration::from_millis(600);
const MESSAGE_STAYS: Duration = Duration::from_millis(1900);
const LEARNED_STAYS: Duration = Duration::from_secs(5);

const ABOVE_FLOOR_DB: f64 = 5.0;
const RANGE_DB: f64 = 24.0;
const FLOOR_WINDOW_SECONDS: f64 = 4.0;
const FLOOR_SHARE: f64 = 0.15;
const SILENCE_DB: f64 = -90.0;
const SMALLEST_RMS: f64 = 1e-9;
const IGNORED_FIRST_LEVELS: u32 = 3;
const LOUDNESS_CURVE: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Listening,
    Loading,
    HandsFree,
    Working,
    Done,
    Message,
}

impl Mode {
    fn from_state(state: &str) -> Option<Mode> {
        match state {
            "listening" => Some(Mode::Listening),
            "loading" => Some(Mode::Loading),
            "hands-free" => Some(Mode::HandsFree),
            "working" => Some(Mode::Working),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Mode::Listening => "listening",
            Mode::Loading => "loading",
            Mode::HandsFree => "hands-free",
            Mode::Working => "working",
            Mode::Done => "done",
            Mode::Message => "message",
        }
    }

    fn is_listening(self) -> bool {
        matches!(self, Mode::Listening | Mode::Loading | Mode::HandsFree)
    }

    fn takes_words(self) -> bool {
        self.is_listening() || self == Mode::Working
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Message {
    pub icon: &'static str,
    pub text: String,
    pub role: &'static str,
    pub chip: Option<&'static str>,
    pub shake: bool,
}

impl Message {
    fn canned(state: &str) -> Option<Message> {
        let (icon, text, role) = match state {
            "muted" => ("microphone-disabled-symbolic", "Microphone is muted", "fg"),
            "failed" => ("dialog-warning-symbolic", "Couldn't type the text", "red"),
            "nothing-yet" => ("edit-paste-symbolic", "Nothing dictated yet", "fg"),
            "failed-undo" => ("dialog-warning-symbolic", "Couldn't undo it", "red"),
            _ => return None,
        };
        Some(Message {
            icon,
            text: text.into(),
            role,
            chip: None,
            shake: state == "failed",
        })
    }

    fn plain(icon: &'static str, text: String) -> Message {
        Message {
            icon,
            text,
            role: "fg",
            chip: None,
            shake: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LearnedWord {
    pub heard: String,
    pub meant: String,
}

#[derive(Debug, PartialEq)]
pub(super) enum Out {
    DoneTimer,
    MessageTimer(Duration, String),
    Level(f64),
    Log(String),
}

#[derive(Clone, Copy, Debug)]
struct HeardLevel {
    at_seconds: f64,
    db: f64,
}

#[derive(Debug)]
struct Loudness {
    heard: Vec<HeardLevel>,
    ignored_left: u32,
}

impl Default for Loudness {
    fn default() -> Loudness {
        Loudness {
            heard: Vec::new(),
            ignored_left: IGNORED_FIRST_LEVELS,
        }
    }
}

impl Loudness {
    fn of(&mut self, rms: f64, now_seconds: f64) -> f64 {
        if rms.is_nan() {
            return 0.0;
        }
        let db = 20.0 * rms.max(SMALLEST_RMS).log10();
        if db < SILENCE_DB {
            return 0.0;
        }
        if self.ignored_left > 0 {
            self.ignored_left -= 1;
            return 0.0;
        }
        self.heard.push(HeardLevel {
            at_seconds: now_seconds,
            db,
        });
        let window_start = now_seconds - FLOOR_WINDOW_SECONDS;
        let first_recent = self
            .heard
            .iter()
            .position(|l| l.at_seconds >= window_start)
            .unwrap_or(self.heard.len());
        self.heard.drain(..first_recent);
        let mut quietest_first: Vec<f64> = self.heard.iter().map(|l| l.db).collect();
        quietest_first.sort_by(f64::total_cmp);
        let floor = quietest_first[floor_index(quietest_first.len())];
        let over_floor = (db - floor - ABOVE_FLOOR_DB) / RANGE_DB;
        clamp_to_unit_nan_as_zero(over_floor).powf(LOUDNESS_CURVE)
    }
}

#[derive(Debug, Default)]
pub(super) struct Pill {
    pub mode: Option<Mode>,
    pub words: String,
    pub message: Option<Message>,
    pub learned: Option<LearnedWord>,
    pub armed: bool,
    pub seq: u64,
    pub message_key: String,
    messages_said: u64,
    pointed: bool,
    expired: bool,
    loudness: Loudness,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a share of a length, floored: from 0 to below the length"
)]
fn floor_index(len: usize) -> usize {
    (len as f64 * FLOOR_SHARE).floor() as usize
}

fn clamp_to_unit_nan_as_zero(x: f64) -> f64 {
    let at_least_zero = if x > 0.0 { x } else { 0.0 };
    if at_least_zero < 1.0 {
        at_least_zero
    } else {
        1.0
    }
}

impl Pill {
    pub(super) fn shown(&self) -> bool {
        self.mode.is_some()
    }

    fn listening(&self) -> bool {
        self.mode.is_some_and(Mode::is_listening)
    }

    fn takes_words(&self) -> bool {
        self.mode.is_some_and(Mode::takes_words)
    }

    pub(super) fn json(&self) -> Value {
        let message = self.message.as_ref().map(|m| {
            json!({"icon": m.icon, "text": m.text, "role": m.role, "chip": m.chip, "shake": m.shake})
        });
        let learned = self
            .learned
            .as_ref()
            .map(|w| json!({"heard": w.heard, "meant": w.meant}));
        json!({
            "mode": self.mode.map(Mode::name),
            "live": self.words,
            "message": message,
            "learned": learned,
            "armed": self.armed,
            "seq": self.seq,
        })
    }

    pub(super) fn command(&mut self, words: &[String], now_seconds: f64) -> Vec<Out> {
        let Some((verb, rest)) = words.split_first() else {
            return Vec::new();
        };
        match (verb.as_str(), rest) {
            ("state", [state, ..]) => self.set_state(state),
            ("level", [rms, ..]) => self.level(rms, now_seconds).into_iter().collect(),
            ("live", _) => {
                self.set_words(rest.first().map_or("", String::as_str));
                Vec::new()
            }
            ("learned", [heard, meant, ..]) => self.learned(heard, meant),
            ("done", _) => self.finish(),
            ("hide", _) => {
                self.hide();
                Vec::new()
            }
            _ => vec![Out::Log(format!("no command {:?}", words.join(" ")))],
        }
    }

    fn level(&mut self, rms: &str, now_seconds: f64) -> Option<Out> {
        if !self.listening() {
            return None;
        }
        let rms = py::float(rms)?;
        let loudness = self.loudness.of(rms, now_seconds);
        if self.mode == Some(Mode::Loading) {
            self.armed = false;
        }
        Some(Out::Level(loudness))
    }

    fn set_words(&mut self, text: &str) {
        if self.takes_words() && text != self.words {
            self.words = text.to_string();
        }
    }

    fn set_state(&mut self, state: &str) -> Vec<Out> {
        if let Some(message) = Message::canned(state) {
            let key = format!("canned:{state}");
            return self.say(message, None, MESSAGE_STAYS, Some(key));
        }
        let Some(mode) = Mode::from_state(state) else {
            return Vec::new();
        };
        if Some(mode) == self.mode {
            return Vec::new();
        }
        if !self.takes_words() {
            self.reset();
        }
        self.mode = Some(mode);
        self.armed = mode == Mode::Loading;
        Vec::new()
    }

    fn reset(&mut self) {
        self.seq += 1;
        self.message = None;
        self.learned = None;
        self.loudness = Loudness::default();
        self.words.clear();
        self.armed = false;
    }

    fn finish(&mut self) -> Vec<Out> {
        if !self.shown() || self.mode == Some(Mode::Message) {
            return Vec::new();
        }
        self.mode = Some(Mode::Done);
        vec![Out::DoneTimer]
    }

    fn learned(&mut self, heard: &str, meant: &str) -> Vec<Out> {
        if self.shown() && self.mode != Some(Mode::Message) {
            return Vec::new();
        }
        let message = Message {
            chip: Some("Undo"),
            ..Message::plain("object-select-symbolic", format!("Learned “{meant}”"))
        };
        let word = LearnedWord {
            heard: heard.to_string(),
            meant: meant.to_string(),
        };
        self.say(message, Some(word), LEARNED_STAYS, None)
    }

    fn say(
        &mut self,
        message: Message,
        learned: Option<LearnedWord>,
        stays: Duration,
        key: Option<String>,
    ) -> Vec<Out> {
        if !self.shown() {
            self.reset();
        }
        self.seq += 1;
        self.mode = Some(Mode::Message);
        self.message = Some(message);
        self.learned = learned;
        self.expired = false;
        self.words.clear();
        self.messages_said += 1;
        self.message_key = key.unwrap_or_else(|| format!("said:{}", self.messages_said));
        vec![Out::MessageTimer(stays, self.message_key.clone())]
    }

    pub(super) fn message_over(&mut self, key: &str) {
        if key == self.message_key {
            self.shown_message_over();
        }
    }

    fn shown_message_over(&mut self) {
        if self.mode != Some(Mode::Message) {
            return;
        }
        if self.learned.is_some() && self.pointed {
            self.expired = true;
            return;
        }
        self.hide();
    }

    pub(super) fn done_over(&mut self) {
        if self.mode == Some(Mode::Done) {
            self.hide();
        }
    }

    pub(super) fn set_pointed(&mut self, pointed: bool) {
        self.pointed = pointed;
        if !pointed && self.expired {
            self.shown_message_over();
        }
    }

    pub(super) fn take_undo(&mut self, heard: &str, meant: &str) -> bool {
        let offered = self.mode == Some(Mode::Message)
            && self
                .learned
                .as_ref()
                .is_some_and(|w| w.heard == heard && w.meant == meant);
        if offered {
            self.learned = None;
        }
        offered
    }

    pub(super) fn forgotten(&mut self, meant: &str) -> Vec<Out> {
        let message = Message::plain("edit-undo-symbolic", format!("Forgot “{meant}”"));
        self.say(message, None, MESSAGE_STAYS, None)
    }

    pub(super) fn forget_failed(&mut self) -> Vec<Out> {
        let message = Message {
            shake: true,
            ..Message::canned("failed-undo").expect("failed-undo is a canned message")
        };
        self.say(
            message,
            None,
            MESSAGE_STAYS,
            Some("canned:failed-undo".into()),
        )
    }

    fn hide(&mut self) {
        self.mode = None;
        self.learned = None;
        self.pointed = false;
        self.expired = false;
    }
}
