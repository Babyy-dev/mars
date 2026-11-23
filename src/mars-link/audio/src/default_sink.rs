use std::io;
use std::path::Path;

use serde_json::Value;

use crate::graph;

const METADATA: &str = "default";
const CONFIGURED_SINK: &str = "default.configured.audio.sink";
const JSON_TYPE: &str = "Spa:String:JSON";

#[must_use]
pub fn value(sink: &str) -> String {
    serde_json::json!({ "name": sink }).to_string()
}

pub async fn set(sink: &str, pipewire_dir: Option<&Path>) -> io::Result<()> {
    graph::metadata(
        &["0", CONFIGURED_SINK, &value(sink), JSON_TYPE],
        pipewire_dir,
    )
    .await
}

pub async fn configured(pipewire_dir: Option<&Path>) -> io::Result<Option<String>> {
    Ok(configured_in(&graph::dump(pipewire_dir).await?))
}

#[must_use]
pub fn configured_in(objects: &[Value]) -> Option<String> {
    objects
        .iter()
        .filter(|object| object["type"] == "PipeWire:Interface:Metadata")
        .filter(|object| object["props"]["metadata.name"] == METADATA)
        .filter_map(|object| object["metadata"].as_array())
        .flatten()
        .find(|entry| entry["subject"] == 0 && entry["key"] == CONFIGURED_SINK)
        .and_then(|entry| {
            let value = &entry["value"];
            match value {
                Value::String(text) => serde_json::from_str::<Value>(text).ok()?["name"]
                    .as_str()
                    .map(str::to_owned),
                _ => value["name"].as_str().map(str::to_owned),
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configured_sink_is_read_from_the_default_metadata() {
        let objects: Vec<Value> = serde_json::from_str(
            r#"[
                {"id": 30, "type": "PipeWire:Interface:Metadata",
                 "props": {"metadata.name": "settings"},
                 "metadata": [{"subject": 0, "key": "default.configured.audio.sink",
                               "value": {"name": "wrong"}}]},
                {"id": 31, "type": "PipeWire:Interface:Metadata",
                 "props": {"metadata.name": "default"},
                 "metadata": [{"subject": 0, "key": "default.audio.sink",
                               "value": {"name": "chosen-by-wireplumber"}},
                              {"subject": 0, "key": "default.configured.audio.sink",
                               "type": "Spa:String:JSON",
                               "value": {"name": "mars-link.speaker.ABCD1234"}}]}
            ]"#,
        )
        .unwrap();
        assert_eq!(
            configured_in(&objects).as_deref(),
            Some("mars-link.speaker.ABCD1234")
        );
        assert_eq!(configured_in(&objects[..1]), None);
        assert_eq!(
            value("mars-link.together"),
            r#"{"name":"mars-link.together"}"#
        );
    }
}
