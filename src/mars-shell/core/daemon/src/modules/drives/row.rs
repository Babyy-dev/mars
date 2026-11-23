use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Usb,
    Card,
    Optical,
    Internal,
    Network,
    Phone,
}

impl Kind {
    fn glyph(self) -> &'static str {
        match self {
            Kind::Usb | Kind::Internal => "drive",
            Kind::Card => "card",
            Kind::Optical => "disc",
            Kind::Network => "network",
            Kind::Phone => "phone",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each verb is allowed or not on its own; the row carries them as named yes/no fields"
)]
pub(super) struct Can {
    pub mount: bool,
    pub unmount: bool,
    pub eject: bool,
    pub power_off: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the wire row's independent facts: mounted, removable, locked, busy"
)]
pub(super) struct Row {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub glyph: &'static str,
    pub path: Option<String>,
    pub mounted: bool,
    pub size: Option<u64>,
    pub free: Option<u64>,
    pub label: String,
    pub fs: String,
    pub removable: bool,
    pub locked: bool,
    pub can: Can,
    pub busy: bool,
}

impl Row {
    pub(super) fn new(id: String, name: String, kind: Kind) -> Row {
        Row {
            id,
            name,
            kind,
            glyph: kind.glyph(),
            path: None,
            mounted: false,
            size: None,
            free: None,
            label: String::new(),
            fs: String::new(),
            removable: true,
            locked: false,
            can: Can::default(),
            busy: false,
        }
    }

    pub(super) fn json(&self) -> Value {
        serde_json::to_value(self).expect("a drive row has only plain fields")
    }
}
