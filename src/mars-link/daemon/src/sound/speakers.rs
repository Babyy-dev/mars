use std::path::Path;
use std::path::PathBuf;
use std::time::Instant;

use mars_link_audio::default_sink;
use mars_link_audio::node::NodeKind;
use mars_link_audio::together;
use mars_link_proto::PublicKey;
use serde::Deserialize;
use serde::Serialize;

use crate::sound::Actor;
use crate::sound::SOUND_OFF;
use crate::sound::device::DeviceSound;
use crate::sound::together::Pick;
use crate::sound::together::TogetherOutput;
use crate::state_files;

const CHOICE_FILE: &str = "speakers.json";
const JOINED_BY: &str = " + ";

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    on: Vec<String>,
    together_made_here: bool,
}

pub(crate) struct OnSpeaker {
    pub(crate) sink: String,
    pub(crate) name: String,
}

pub(crate) struct Speakers {
    on: Vec<String>,
    together_made_here: bool,
    file: PathBuf,
    pipewire_dir: Option<PathBuf>,
}

impl Speakers {
    pub(crate) fn new(state_dir: &Path, pipewire_dir: Option<PathBuf>) -> Self {
        let file = state_dir.join(CHOICE_FILE);
        let saved = state_files::read_json::<Saved>(&file)
            .inspect_err(|error| log::warn!("the speaker choices weren't read back: {error}"))
            .ok()
            .flatten()
            .unwrap_or_default();
        Self {
            on: saved.on,
            together_made_here: saved.together_made_here,
            file,
            pipewire_dir,
        }
    }

    pub(crate) fn is_on(&self, device: &str) -> bool {
        self.on.iter().any(|key| key == device)
    }

    fn save(&self) -> Result<(), String> {
        state_files::write_private_json(
            &self.file,
            &Saved {
                on: self.on.clone(),
                together_made_here: self.together_made_here,
            },
        )
        .map_err(|error| format!("the speaker choice wasn't saved: {error}"))
    }

    pub(crate) fn choose(&mut self, device: &str, on: bool) -> Result<(), String> {
        if self.is_on(device) == on {
            return Ok(());
        }
        if on {
            self.on.push(device.to_owned());
        } else {
            self.on.retain(|key| key != device);
        }
        self.save()
    }

    pub(crate) fn forget(&mut self, device: &str) {
        if let Err(error) = self.choose(device, false) {
            log::warn!("{error}");
        }
    }

    pub(crate) fn together_picked_elsewhere(&mut self) {
        if std::mem::replace(&mut self.together_made_here, false)
            && let Err(error) = self.save()
        {
            log::warn!("{error}");
        }
    }

    pub(crate) async fn moved_to(&mut self, on: &[OnSpeaker], together: &mut TogetherOutput) {
        let target = match on {
            [] => return,
            [only] => {
                self.drop_own_together(together).await;
                only.sink.clone()
            }
            _ => {
                let pick = if self.together_made_here || !together.pick.wanted() {
                    own_pick(on)
                } else {
                    let mut pick = together.pick.clone();
                    for speaker in on {
                        if !pick.sinks.contains(&speaker.sink) {
                            pick.sinks.push(speaker.sink.clone());
                        }
                    }
                    pick
                };
                self.made_here(self.together_made_here || !together.pick.wanted());
                if let Err(error) = together.set(pick).await {
                    log::warn!("sound didn't move to the together output: {error}");
                    return;
                }
                together::NODE_NAME.to_owned()
            }
        };
        self.make_default(&target).await;
    }

    pub(crate) async fn left(
        &mut self,
        sink: &str,
        on: &[OnSpeaker],
        together: &mut TogetherOutput,
    ) {
        let was = default_sink::configured(self.pipewire_dir.as_deref())
            .await
            .ok()
            .flatten();
        if together.pick.sinks.iter().any(|member| member == sink) {
            let pick = if self.together_made_here {
                if on.len() >= 2 {
                    own_pick(on)
                } else {
                    self.made_here(false);
                    Pick::default()
                }
            } else {
                let mut pick = together.pick.clone();
                pick.sinks.retain(|member| member != sink);
                pick
            };
            if let Err(error) = together.set(pick).await {
                log::warn!("the together output wasn't changed: {error}");
            }
        }
        let moved_away = was.as_deref() == Some(sink)
            || (was.as_deref() == Some(together::NODE_NAME) && !together.pick.wanted());
        if !moved_away {
            return;
        }
        if together.pick.wanted() && self.together_made_here {
            self.make_default(together::NODE_NAME).await;
        } else if let [only] = on {
            self.make_default(&only.sink).await;
        }
    }

    async fn drop_own_together(&mut self, together: &mut TogetherOutput) {
        if !self.together_made_here {
            return;
        }
        self.made_here(false);
        if let Err(error) = together.set(Pick::default()).await {
            log::warn!("the together output wasn't removed: {error}");
        }
    }

    fn made_here(&mut self, made: bool) {
        if self.together_made_here != made {
            self.together_made_here = made;
            if let Err(error) = self.save() {
                log::warn!("{error}");
            }
        }
    }

    async fn make_default(&self, sink: &str) {
        if let Err(error) = default_sink::set(sink, self.pipewire_dir.as_deref()).await {
            log::warn!("sound didn't move to {sink}: {error}");
        }
    }
}

impl Actor {
    pub(super) async fn set_speaker(&mut self, device: &str, on: bool) -> Result<(), String> {
        if self.place.is_none() {
            return Err(SOUND_OFF.to_owned());
        }
        let key: PublicKey = device
            .parse()
            .map_err(|_| format!("{device} is not a device key"))?;
        let linked = self
            .devices
            .get(&key)
            .is_some_and(|sound| sound.unlinked_since.is_none());
        if !linked && (on || !self.speakers.is_on(device)) {
            return Err(format!("{device} isn't linked"));
        }
        if on && !self.supports(device, NodeKind::Speaker) {
            return Err(format!("{device} can't play sound"));
        }
        self.speakers.choose(device, on)?;
        let Some(sound) = self.devices.get_mut(&key) else {
            return Ok(());
        };
        if on {
            if sound.speaker.as_ref().is_some_and(|node| node.ready) {
                self.speakers_moved().await;
            } else {
                sound.speaker_moves = true;
                self.make_node(key, NodeKind::Speaker, Instant::now());
            }
            return Ok(());
        }
        let was_ready = sound.speaker.take().is_some_and(|node| node.ready);
        sound.quiet();
        if was_ready {
            let sink = sound.speaker_name();
            self.speaker_left(&sink).await;
        }
        Ok(())
    }

    pub(super) fn speaker_wanted(&self, device: &str) -> bool {
        self.supports(device, NodeKind::Speaker)
            && self.place.is_some()
            && self.speakers.is_on(device)
    }

    fn on_speakers(&self) -> Vec<OnSpeaker> {
        let mut on: Vec<(&str, OnSpeaker)> = self
            .devices
            .values()
            .filter(|sound| self.speakers.is_on(&sound.key))
            .filter(|sound| sound.speaker.as_ref().is_some_and(|node| node.ready))
            .map(|sound| {
                (
                    sound.key.as_str(),
                    OnSpeaker {
                        sink: sound.speaker_name(),
                        name: sound.name.clone(),
                    },
                )
            })
            .collect();
        on.sort_by(|one, other| one.0.cmp(other.0));
        on.into_iter().map(|(_, speaker)| speaker).collect()
    }

    pub(super) async fn speakers_moved(&mut self) {
        let on = self.on_speakers();
        self.speakers.moved_to(&on, &mut self.together).await;
    }

    async fn speaker_left(&mut self, sink: &str) {
        let on = self.on_speakers();
        self.speakers.left(sink, &on, &mut self.together).await;
    }

    pub(super) async fn forget_device(&mut self, device: PublicKey) {
        if let Some(sound) = self.devices.remove(&device) {
            self.speaker_gone(&sound).await;
        }
        self.speakers.forget(&device.to_string());
    }

    pub(super) async fn speaker_gone(&mut self, sound: &DeviceSound) {
        if self.place.is_some()
            && self.speakers.is_on(&sound.key)
            && sound.speaker.as_ref().is_some_and(|node| node.ready)
        {
            self.speaker_left(&sound.speaker_name()).await;
        }
    }
}

fn own_pick(on: &[OnSpeaker]) -> Pick {
    Pick {
        sinks: on.iter().map(|speaker| speaker.sink.clone()).collect(),
        description: on
            .iter()
            .map(|speaker| speaker.name.as_str())
            .collect::<Vec<_>>()
            .join(JOINED_BY),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_are_kept_for_the_next_start_and_default_to_off() {
        let dir = std::env::temp_dir().join(format!("mars-link-speakers-{}", std::process::id()));
        let mut speakers = Speakers::new(&dir, None);
        assert!(!speakers.is_on("a"));
        speakers.choose("a", true).unwrap();
        speakers.choose("b", true).unwrap();
        speakers.choose("a", false).unwrap();
        let read_back = Speakers::new(&dir, None);
        assert!(!read_back.is_on("a"));
        assert!(read_back.is_on("b"));
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &std::fs::metadata(dir.join(CHOICE_FILE))
                .unwrap()
                .permissions(),
        );
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_together_made_by_the_buttons_names_its_devices() {
        let on = [
            OnSpeaker {
                sink: "mars-link.speaker.A".to_owned(),
                name: "Tab Speaker".to_owned(),
            },
            OnSpeaker {
                sink: "mars-link.speaker.B".to_owned(),
                name: "Phone Speaker".to_owned(),
            },
        ];
        assert_eq!(
            own_pick(&on),
            Pick {
                sinks: vec![
                    "mars-link.speaker.A".to_owned(),
                    "mars-link.speaker.B".to_owned()
                ],
                description: "Tab Speaker + Phone Speaker".to_owned(),
            }
        );
    }
}
