use mars_link_camera::packets::ACK_EVERY;
use mars_link_proto::PublicKey;
use serde_json::Value;

pub(crate) type CameraRow = (String, String, String, Vec<String>);

const PREFERRED_LENS: &str = "back";
const OFF: &str = "off";
const READY: &str = "ready";
const STARTING: &str = "starting";
const ON: &str = "on";
const ALLOW: &str = "allow";
const DENIED: &str = "denied";
const BUSY: &str = "busy";
const ASKS_FOR_ALLOW: &str = "waits for Allow on the device";
const MAY_NOT: &str = "the app may not use the camera";
const IN_USE: &str = "another app on the device is using the camera";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Feed {
    OffInThisMode,
    NotRunning,
    Running,
}

impl Feed {
    pub(crate) fn detail(self) -> &'static str {
        match self {
            Feed::OffInThisMode => super::OFF_IN_THIS_MODE,
            Feed::NotRunning => super::NOT_RUNNING,
            Feed::Running => "",
        }
    }
}

pub(crate) struct CameraDevice {
    pub(crate) peer: PublicKey,
    pub(crate) name: String,
    pub(crate) state: String,
    pub(crate) lenses: Vec<String>,
    pub(crate) offered: Option<(String, Vec<String>)>,
    pub(crate) started: Option<String>,
    pub(crate) waits_for_keyframe: bool,
    frames: u32,
}

impl CameraDevice {
    pub(crate) fn new(peer: PublicKey, name: String) -> Self {
        Self {
            peer,
            name,
            state: String::new(),
            lenses: Vec::new(),
            offered: None,
            started: None,
            waits_for_keyframe: false,
            frames: 0,
        }
    }

    pub(crate) fn told(&mut self, body: &Value) {
        let state = body.get("state").and_then(Value::as_str);
        state.unwrap_or_default().clone_into(&mut self.state);
        self.lenses = body
            .get("lenses")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|lens| !lens.is_empty())
            .map(str::to_owned)
            .collect();
    }

    pub(crate) fn offerable(&self) -> bool {
        !self.lenses.is_empty()
    }

    pub(crate) fn lens_for(&self, chosen: Option<&String>) -> String {
        chosen
            .filter(|lens| self.lenses.contains(lens))
            .or_else(|| self.lenses.iter().find(|lens| *lens == PREFERRED_LENS))
            .or_else(|| self.lenses.first())
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn start(&mut self, lens: Option<String>) {
        self.started = lens;
        self.frames = 0;
        self.waits_for_keyframe = false;
    }

    pub(crate) fn frame_arrived(&mut self) -> bool {
        self.frames = self.frames.wrapping_add(1);
        self.frames.is_multiple_of(ACK_EVERY)
    }

    pub(crate) fn row(&self, key: &str, feed: Feed, showing: &str) -> CameraRow {
        let (state, detail) = match (feed, self.state.as_str()) {
            (Feed::OffInThisMode | Feed::NotRunning, _) => (OFF, feed.detail()),
            (Feed::Running, ALLOW) => (ALLOW, ASKS_FOR_ALLOW),
            (Feed::Running, DENIED) => (DENIED, MAY_NOT),
            (Feed::Running, BUSY) => (BUSY, IN_USE),
            (Feed::Running, _) if self.started.is_some() && showing == key => (ON, ""),
            (Feed::Running, _) if self.started.is_some() => (STARTING, ""),
            (Feed::Running, _) => (READY, ""),
        };
        (
            key.to_owned(),
            state.to_owned(),
            detail.to_owned(),
            self.lenses.clone(),
        )
    }
}

#[cfg(test)]
mod tests {
    use mars_link_proto::Identity;
    use serde_json::json;

    use super::*;

    fn device(state: &str, lenses: &[&str]) -> CameraDevice {
        let mut device = CameraDevice::new(Identity::generate().public(), "Tab".to_owned());
        device.told(&json!({"state": state, "lenses": lenses}));
        device
    }

    fn state_of(device: &CameraDevice, feed: Feed, showing: &str) -> (String, String) {
        let (_, state, detail, _) = device.row("K", feed, showing);
        (state, detail)
    }

    #[test]
    fn the_back_lens_is_the_default_and_a_choice_it_lacks_is_passed_over() {
        let both = device("idle", &["front", "back"]);
        assert_eq!(both.lens_for(None), "back");
        assert_eq!(both.lens_for(Some(&"front".to_owned())), "front");
        let front = device("idle", &["front"]);
        assert_eq!(front.lens_for(Some(&"back".to_owned())), "front");
        assert!(!device("idle", &[]).offerable());
    }

    #[test]
    fn rows_follow_the_feed_the_device_and_the_screen() {
        let mut camera = device("idle", &["back"]);
        assert_eq!(
            state_of(&camera, Feed::NotRunning, ""),
            ("off".to_owned(), super::super::NOT_RUNNING.to_owned())
        );
        assert_eq!(state_of(&camera, Feed::Running, "").0, "ready");
        camera.start(Some("back".to_owned()));
        assert_eq!(state_of(&camera, Feed::Running, "").0, "starting");
        assert_eq!(state_of(&camera, Feed::Running, "K").0, "on");
        camera.told(&json!({"state": "allow", "lenses": ["back"]}));
        assert_eq!(
            state_of(&camera, Feed::Running, "K"),
            ("allow".to_owned(), ASKS_FOR_ALLOW.to_owned())
        );
    }

    #[test]
    fn every_fifteenth_frame_is_acknowledged() {
        let mut camera = device("streaming", &["back"]);
        camera.start(Some("back".to_owned()));
        let acked: Vec<bool> = (0..30).map(|_| camera.frame_arrived()).collect();
        assert_eq!(acked.iter().filter(|due| **due).count(), 2);
        assert!(acked[14] && acked[29]);
    }
}
