use std::path::Path;

use serde_json::{Map, Value, json};

use super::super::trash;

fn access(path: &Path, wanted: rustix::fs::Access) -> bool {
    rustix::fs::access(path, wanted).is_ok()
}

#[derive(Clone, Copy, Debug)]
pub(in super::super) struct PlaceFacts {
    exists: bool,
    readable: bool,
    writable: bool,
    trash: &'static str,
    space: Option<Space>,
}

#[derive(Clone, Copy, Debug)]
struct Space {
    free: u64,
    total: u64,
}

impl Space {
    fn of(path: &Path) -> Option<Space> {
        let stats = rustix::fs::statvfs(path).ok()?;
        Some(Space {
            free: stats.f_bavail.checked_mul(stats.f_frsize)?,
            total: stats.f_blocks.checked_mul(stats.f_frsize)?,
        })
    }
}

impl Default for PlaceFacts {
    fn default() -> PlaceFacts {
        PlaceFacts {
            exists: false,
            readable: false,
            writable: false,
            trash: trash::TrashPlace::Refused { why: "" }.as_str(),
            space: None,
        }
    }
}

impl PlaceFacts {
    #[must_use]
    pub(in super::super) fn to_wire(self) -> Value {
        Value::Object(self.wire_fields())
    }

    pub(super) fn wire_fields(self) -> Map<String, Value> {
        Map::from_iter([
            ("exists".into(), json!(self.exists)),
            ("readable".into(), json!(self.readable)),
            ("writable".into(), json!(self.writable)),
            ("trash".into(), json!(self.trash)),
            ("free".into(), json!(self.space.map(|space| space.free))),
            ("total".into(), json!(self.space.map(|space| space.total))),
        ])
    }

    #[must_use]
    pub(in super::super) fn from_wire(wire: &Value) -> PlaceFacts {
        let flag = |key: &str| wire[key].as_bool().unwrap_or(false);
        let trash = ["home", "drive"]
            .into_iter()
            .find(|known| wire["trash"].as_str() == Some(known))
            .unwrap_or_else(|| PlaceFacts::default().trash);
        let space = wire["free"]
            .as_u64()
            .zip(wire["total"].as_u64())
            .map(|(free, total)| Space { free, total });
        PlaceFacts {
            exists: flag("exists"),
            readable: flag("readable"),
            writable: flag("writable"),
            trash,
            space,
        }
    }

    #[must_use]
    pub(in super::super) fn inside_archive(found: bool) -> PlaceFacts {
        PlaceFacts {
            exists: found,
            readable: found,
            ..PlaceFacts::default()
        }
    }

    #[must_use]
    pub(in super::super) fn of(path: &Path) -> PlaceFacts {
        PlaceFacts {
            exists: path.is_dir(),
            readable: access(path, rustix::fs::Access::READ_OK),
            writable: access(path, rustix::fs::Access::WRITE_OK),
            trash: trash::MountTable::read().place_for(path).as_str(),
            space: Space::of(path),
        }
    }
}
