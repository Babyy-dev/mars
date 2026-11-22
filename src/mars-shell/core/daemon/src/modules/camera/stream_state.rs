use std::fs;
use std::path::{Path, PathBuf};

pub(super) const FOLDER: &str = "mars-camera";
pub(super) const FILE: &str = "state";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Intel,
    Libcamera,
}

impl Source {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Source::Intel => "intel",
            Source::Libcamera => "libcamera",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct StreamState {
    pub on: bool,
    pub stream: Option<u32>,
    pub source: Option<Source>,
    pub preview: bool,
    pub switched_off: bool,
}

#[must_use]
pub(super) fn folder() -> PathBuf {
    mars_core_proto::paths::runtime_dir().join(FOLDER)
}

impl StreamState {
    #[must_use]
    pub(super) fn read(folder: &Path) -> StreamState {
        fs::read_to_string(folder.join(FILE))
            .map(|text| StreamState::parse(&text))
            .unwrap_or_default()
    }

    #[must_use]
    fn parse(text: &str) -> StreamState {
        let mut state = StreamState::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "on" => state.on = value == "1",
                "stream" => state.stream = value.parse().ok().filter(|&pid| pid != 0),
                "engine" => {
                    state.source = match value {
                        "intel" => Some(Source::Intel),
                        "libcamera" => Some(Source::Libcamera),
                        _ => None,
                    };
                }
                "preview" => state.preview = value == "1",
                "switched_off" => state.switched_off = value == "1",
                _ => {}
            }
        }
        if !state.on {
            state.stream = None;
            state.source = None;
        }
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monitors_file_reads_as_written() {
        let on = StreamState::parse("on = 1\nstream = 12345\nengine = intel\npreview = 1\n");
        assert_eq!(
            on,
            StreamState {
                on: true,
                stream: Some(12345),
                source: Some(Source::Intel),
                preview: true,
                switched_off: false,
            }
        );
        let off = StreamState::parse(
            "on = 0\nstream = 0\nengine = none\npreview = 1\nswitched_off = 1\n",
        );
        assert_eq!(
            off,
            StreamState {
                preview: true,
                switched_off: true,
                ..StreamState::default()
            }
        );
        assert_eq!(StreamState::parse(""), StreamState::default());
    }
}
