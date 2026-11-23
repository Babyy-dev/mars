use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use mars_link_audio::node::NodeKind;
use mars_link_audio::node::node_name;
use mars_link_audio::one_microphone;
use mars_link_proto::PublicKey;
use serde::Deserialize;
use serde::Serialize;
use tokio::process::Child;

use crate::state_files;

const CHOICE_FILE: &str = "microphone.json";
const WARM_LONGEST: Duration = Duration::from_secs(3);
const FILLED_AFTER: Duration = Duration::from_millis(150);
const KEEP_WARM: Duration = Duration::from_secs(1);

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    source: String,
}

struct Warming {
    _reader: Child,
    aim_at: Instant,
    stop_at: Option<Instant>,
}

pub(crate) struct OneMicrophone {
    pub(crate) source: String,
    file: PathBuf,
    pipewire_dir: Option<PathBuf>,
    warming: Option<Warming>,
}

impl OneMicrophone {
    pub(crate) fn new(state_dir: &Path, pipewire_dir: Option<PathBuf>) -> Self {
        let file = state_dir.join(CHOICE_FILE);
        let source = state_files::read_json::<Saved>(&file)
            .inspect_err(|error| log::warn!("the microphone choice wasn't read back: {error}"))
            .ok()
            .flatten()
            .unwrap_or_default()
            .source;
        Self {
            source,
            file,
            pipewire_dir,
            warming: None,
        }
    }

    fn input(&self) -> Option<String> {
        (!self.source.is_empty()).then(|| node_name(NodeKind::Microphone, &self.source))
    }

    pub(crate) async fn choose(&mut self, source: String, live: bool) -> Result<(), String> {
        if !source.is_empty() && source.parse::<PublicKey>().is_err() {
            return Err(format!("{source} is not a device key"));
        }
        if source == self.source {
            if live {
                self.aim_unless_recording().await;
            }
            return Ok(());
        }
        state_files::write_private_json(
            &self.file,
            &Saved {
                source: source.clone(),
            },
        )
        .map_err(|error| format!("the microphone choice wasn't saved: {error}"))?;
        self.source = source;
        self.warming = None;
        if live {
            self.hand_over().await;
        }
        Ok(())
    }

    async fn hand_over(&mut self) {
        let Some(input) = self.input() else {
            self.aim().await;
            return;
        };
        let objects = one_microphone::objects(self.pipewire_dir.as_deref())
            .await
            .unwrap_or_default();
        let cold = one_microphone::running(&objects, one_microphone::NODE_NAME)
            && one_microphone::present(&objects, &input)
            && !one_microphone::running(&objects, &input);
        if !cold {
            self.aim().await;
            return;
        }
        match one_microphone::warm(&input, self.pipewire_dir.as_deref()) {
            Ok(reader) => {
                self.warming = Some(Warming {
                    _reader: reader,
                    aim_at: Instant::now() + WARM_LONGEST,
                    stop_at: None,
                });
            }
            Err(error) => {
                log::warn!("{input} wasn't started before the switch: {error}");
                self.aim().await;
            }
        }
    }

    pub(crate) async fn aim(&self) {
        if let Err(error) =
            one_microphone::aim(self.input().as_deref(), self.pipewire_dir.as_deref()).await
        {
            log::info!("the microphone choice waits: {error}");
        }
    }

    pub(crate) async fn input_made(&self, device: &str) {
        if device == self.source {
            self.aim_unless_recording().await;
        }
    }

    async fn aim_unless_recording(&self) {
        let objects = one_microphone::objects(self.pipewire_dir.as_deref())
            .await
            .unwrap_or_default();
        if !one_microphone::running(&objects, one_microphone::NODE_NAME) {
            self.aim().await;
        }
    }

    pub(crate) fn device_recording(&mut self, device: &str, now: Instant) {
        if device != self.source {
            return;
        }
        if let Some(warming) = self
            .warming
            .as_mut()
            .filter(|warming| warming.stop_at.is_none())
        {
            warming.aim_at = warming.aim_at.min(now + FILLED_AFTER);
        }
    }

    pub(crate) fn next_wake(&self) -> Option<Instant> {
        self.warming
            .as_ref()
            .map(|warming| warming.stop_at.unwrap_or(warming.aim_at))
    }

    pub(crate) async fn woke(&mut self, now: Instant) {
        let Some(warming) = &self.warming else {
            return;
        };
        match warming.stop_at {
            Some(stop_at) if stop_at <= now => self.warming = None,
            None if warming.aim_at <= now => {
                self.aim().await;
                if let Some(warming) = self.warming.as_mut() {
                    warming.stop_at = Some(now + KEEP_WARM);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_choice_is_checked_and_kept_for_the_next_start() {
        let dir = std::env::temp_dir().join(format!("mars-link-microphone-{}", std::process::id()));
        let mut microphone = OneMicrophone::new(&dir, None);
        assert_eq!(microphone.source, "");
        assert!(microphone.choose("laptop".to_owned(), false).await.is_err());
        let device = mars_link_proto::Identity::generate().public().to_string();
        microphone.choose(device.clone(), false).await.unwrap();
        assert_eq!(OneMicrophone::new(&dir, None).source, device);
        microphone.choose(String::new(), false).await.unwrap();
        assert_eq!(OneMicrophone::new(&dir, None).source, "");
        assert!(microphone.input().is_none());
        std::fs::remove_dir_all(dir).ok();
    }
}
