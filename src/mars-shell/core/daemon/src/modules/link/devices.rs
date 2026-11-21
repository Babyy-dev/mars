use serde_json::{Value, json};

pub(super) type Row = (String, String, String, String);

const UNNAMED: &str = "Unnamed device";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Via {
    NotLinked,
    Network,
    Cable,
}

impl Via {
    fn of(word: &str) -> Via {
        match word {
            "" => Via::NotLinked,
            "cable" => Via::Cable,
            _ => Via::Network,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Via::NotLinked => "",
            Via::Network => "network",
            Via::Cable => "cable",
        }
    }

    fn state(self) -> &'static str {
        match self {
            Via::NotLinked => "Not nearby",
            Via::Network => "Connected over Wi-Fi",
            Via::Cable => "Connected by cable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Device {
    pub id: String,
    pub name: String,
    via: Via,
}

impl Device {
    fn from_row((id, name, via, _last_address): Row) -> Device {
        let name = match name.trim() {
            "" => UNNAMED.to_string(),
            trimmed => trimmed.to_string(),
        };
        Device {
            id,
            name,
            via: Via::of(&via),
        }
    }

    pub(super) fn json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "via": self.via.word(),
            "state": self.via.state(),
        })
    }
}

pub(super) fn listed(rows: Vec<Row>) -> Vec<Device> {
    rows.into_iter().rev().map(Device::from_row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, name: &str, via: &str) -> Row {
        (id.into(), name.into(), via.into(), "192.0.2.7".into())
    }

    #[test]
    fn each_way_of_being_linked_has_its_own_words_and_the_newest_pair_comes_first() {
        let devices = listed(vec![
            row("c", "Tablet", ""),
            row("b", "Phone", "network"),
            row("a", "phone", "cable"),
        ]);
        let shown: Vec<Value> = devices.iter().map(Device::json).collect();
        assert_eq!(
            shown,
            vec![
                json!({"id": "a", "name": "phone", "via": "cable", "state": "Connected by cable"}),
                json!({"id": "b", "name": "Phone", "via": "network", "state": "Connected over Wi-Fi"}),
                json!({"id": "c", "name": "Tablet", "via": "", "state": "Not nearby"}),
            ]
        );
    }

    #[test]
    fn a_way_not_known_yet_still_counts_as_connected() {
        let devices = listed(vec![row("a", "  ", "radio")]);
        assert_eq!(
            devices[0].json(),
            json!({"id": "a", "name": UNNAMED, "via": "network", "state": "Connected over Wi-Fi"})
        );
    }
}
