use std::collections::HashMap;

use zbus::zvariant::{OwnedValue, Value};

/// The call there is right now; all empty when there is none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Call {
    pub id: String,
    pub chat: String,
    pub name: String,
    pub picture: String,
    /// "ringing" (theirs, yours to answer), "calling" (yours, not answered yet),
    /// "connecting", "active".
    pub state: String,
    pub incoming: bool,
    pub video: bool,
    /// Your microphone is off.
    pub muted: bool,
    /// When it started ringing, then when it connected (s).
    pub since: i64,
    /// Your camera is on; theirs is (their video is coming).
    pub camera: bool,
    pub their_video: bool,
    /// Where the shell reads the call's video (H.264 as it travels; see whatsapp/video.rs):
    /// theirs, and yours (to show you yourself). Empty without video.
    pub video_in: String,
    pub video_out: String,
    /// Their picture is to be shown turned this many quarter turns (their phone's way up).
    pub turned: u8,
    /// What's wrong with your camera: "" nothing, "off" (switched off with the camera key),
    /// "silent" (on, and no picture has come).
    pub camera_note: String,
    /// A screen (or a window) of yours is shared, in your camera's place.
    pub sharing: bool,
    /// A group call: who's in it (but you) as (id, name, state: "connected", "ringing"…,
    /// hand raised, their picture's file or ""), your own hand raised, and the pictures of those whose camera is on as
    /// (id, pipe, quarter turns): each its own pipe of H.264 (video_in is a two-person call's).
    pub group: bool,
    pub people: Vec<(String, String, String, bool, String)>,
    pub hand: bool,
    pub pictures: Vec<(String, String, u8)>,
}

impl Call {
    /// As the bus carries it: a dict (a property can't be a struct of our own).
    pub(super) fn dict(self) -> HashMap<String, OwnedValue> {
        let fields: [(&str, Value); 20] = [
            ("id", self.id.into()),
            ("chat", self.chat.into()),
            ("name", self.name.into()),
            ("picture", self.picture.into()),
            ("state", self.state.into()),
            ("incoming", self.incoming.into()),
            ("video", self.video.into()),
            ("muted", self.muted.into()),
            ("since", self.since.into()),
            ("camera", self.camera.into()),
            ("their_video", self.their_video.into()),
            ("video_in", self.video_in.into()),
            ("video_out", self.video_out.into()),
            ("turned", self.turned.into()),
            ("camera_note", self.camera_note.into()),
            ("sharing", self.sharing.into()),
            ("group", self.group.into()),
            ("people", self.people.into()),
            ("hand", self.hand.into()),
            ("pictures", self.pictures.into()),
        ];
        fields
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_string(), value.try_into_owned().ok()?)))
            .collect()
    }
}
