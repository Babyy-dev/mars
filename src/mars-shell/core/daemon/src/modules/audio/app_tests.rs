use std::collections::BTreeMap;

use super::endpoints::{self, Kind, Level, NodeIn};
use super::pw::Dict;
use crate::modules::sounds::SYSTEM_SOUND_PROPERTY;

const RUNNING: i32 = 3;

fn stream(props: &[(&str, &str)]) -> Dict {
    let mut stream: Dict = props
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect();
    stream.insert("media.class".into(), "Stream/Output/Audio".into());
    stream
}

#[test]
fn the_shells_own_sounds_are_not_listed_as_apps() {
    let browser = stream(&[("application.name", "Zen")]);
    let alert = stream(&[
        ("application.name", "pw-play"),
        (SYSTEM_SOUND_PROPERTY, "true"),
    ]);
    let keys = stream(&[
        ("application.name", "PipeWire ALSA [mars-core]"),
        (SYSTEM_SOUND_PROPERTY, "true"),
    ]);
    let call = stream(&[("application.name", "PipeWire ALSA [mars-inbox]")]);
    let nodes: Vec<NodeIn> = [&browser, &alert, &keys, &call]
        .into_iter()
        .zip(40..)
        .map(|(props, id)| NodeIn {
            id,
            props,
            state: RUNNING,
        })
        .collect();
    let apps = endpoints::endpoints(Kind::Stream, &nodes, &BTreeMap::new(), None, &|_| {
        Level::default()
    });
    let labels: Vec<&str> = apps.iter().map(|app| app.label.as_str()).collect();
    assert_eq!(labels, ["Zen", "PipeWire ALSA [mars-inbox]"]);
}
