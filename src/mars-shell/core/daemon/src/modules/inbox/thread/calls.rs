#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum PageKind {
    Opening,
    Older,
}

#[derive(Clone, Debug, PartialEq)]
pub(in super::super) enum Call {
    Messages {
        serial: u64,
        before: i64,
        kind: PageKind,
    },
    Pins {
        serial: u64,
    },
    Viewing(bool),
    MoreHistory,
    MarkRead,
    Media {
        serial: u64,
        id: String,
        made: u64,
    },
    MapTiles {
        latitude: f64,
        longitude: f64,
    },
}
