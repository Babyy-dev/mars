use serde_json::{Value, json};

use super::device_kind::DeviceKind;

pub(super) const BAR_TOPIC: &str = "link.bar";
const SEVERAL: &str = "devices";

pub(super) struct Linked<'a> {
    pub name: &'a str,
    pub kind: DeviceKind,
}

pub(super) fn bar(linked: &[Linked<'_>], progress: f64, finished: u64) -> Value {
    let glyph = match linked {
        [] => return Value::Null,
        [only] => only.kind.word(),
        _ => SEVERAL,
    };
    let names: Vec<&str> = linked.iter().map(|device| device.name).collect();
    json!({
        "glyph": glyph,
        "tooltip": names.join(", "),
        "progress": progress,
        "finished": finished,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_linked_hides_the_icon() {
        assert_eq!(bar(&[], -1.0, 0), Value::Null);
    }

    #[test]
    fn one_device_shows_its_own_kind_and_several_show_the_group() {
        let tablet = Linked {
            name: "Tab",
            kind: DeviceKind::Tablet,
        };
        let phone = Linked {
            name: "Phone",
            kind: DeviceKind::Phone,
        };
        assert_eq!(
            bar(&[tablet], 0.25, 3),
            json!({"glyph": "tablet", "tooltip": "Tab", "progress": 0.25, "finished": 3})
        );
        let both = [
            Linked {
                name: "Phone",
                kind: DeviceKind::Phone,
            },
            Linked {
                name: "Tab",
                kind: DeviceKind::Tablet,
            },
        ];
        assert_eq!(bar(&both, -1.0, 0)["glyph"], "devices");
        assert_eq!(bar(&both, -1.0, 0)["tooltip"], "Phone, Tab");
        assert_eq!(bar(&[phone], -1.0, 0)["glyph"], "phone");
    }
}
