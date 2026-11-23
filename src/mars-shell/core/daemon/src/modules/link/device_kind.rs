use serde_json::Value;

const TABLET_SHORT_SIDE: u64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DeviceKind {
    Phone,
    Tablet,
}

impl DeviceKind {
    pub(super) fn of(arranged: Option<&Value>) -> DeviceKind {
        let side = |name: &str| arranged.and_then(|device| device["screen"][name].as_u64());
        match side("width").zip(side("height")) {
            Some((width, height)) if width.min(height) >= TABLET_SHORT_SIDE => DeviceKind::Tablet,
            _ => DeviceKind::Phone,
        }
    }

    pub(super) fn word(self) -> &'static str {
        match self {
            DeviceKind::Phone => "phone",
            DeviceKind::Tablet => "tablet",
        }
    }
}

pub(super) fn arranged<'a>(arrangement: &'a Value, key: &str) -> Option<&'a Value> {
    listed(&arrangement["devices"], key)
}

pub(super) fn drawn<'a>(arrangement: &'a Value, key: &str) -> Option<&'a Value> {
    arranged(arrangement, key).or_else(|| listed(&arrangement["paired"], key))
}

fn listed<'a>(devices: &'a Value, key: &str) -> Option<&'a Value> {
    devices
        .as_array()?
        .iter()
        .find(|device| device["id"] == key)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_short_side_of_600_logical_px_makes_a_tablet_whichever_way_it_is_held() {
        let arrangement = json!({"devices": [
            {"id": "tab", "screen": {"width": 1280, "height": 800}},
            {"id": "tab-turned", "screen": {"width": 600, "height": 960}},
            {"id": "phone", "screen": {"width": 412, "height": 915}},
        ]});
        let kind = |key| DeviceKind::of(arranged(&arrangement, key));
        assert_eq!(kind("tab"), DeviceKind::Tablet);
        assert_eq!(kind("tab-turned"), DeviceKind::Tablet);
        assert_eq!(kind("phone"), DeviceKind::Phone);
        assert_eq!(kind("never-told"), DeviceKind::Phone);
    }
}
