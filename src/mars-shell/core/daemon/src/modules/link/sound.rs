use serde_json::{Map, Value, json};

use super::service::Service;
use crate::mailbox::CmdError;
use crate::util::bus_call::CallError;

pub(in crate::modules) type Row = (String, String, String, String, String, String);
pub(in crate::modules) type Together = (Vec<String>, String);

const MIN_TOGETHER: usize = 2;
const SPEAKER_OFF: &str = "off";

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Sound {
    rows: Vec<Row>,
    together: Together,
}

impl Sound {
    pub(super) fn new(rows: Vec<Row>, together: Together) -> Sound {
        Sound { rows, together }
    }

    pub(super) fn speakers_on(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|(_, _, _, speaker_state, _, _)| {
                !matches!(speaker_state.as_str(), "" | SPEAKER_OFF)
            })
            .map(|(key, ..)| key.clone())
            .collect()
    }

    pub(super) fn json(&self) -> Value {
        let mut nodes = Map::new();
        for (key, name, speaker, speaker_state, microphone, microphone_state) in &self.rows {
            if !speaker.is_empty() {
                nodes.insert(
                    speaker.clone(),
                    node("speaker", key, name, &speaker_note(speaker_state, name)),
                );
            }
            if !microphone.is_empty() {
                nodes.insert(
                    microphone.clone(),
                    node(
                        "microphone",
                        key,
                        name,
                        &microphone_note(microphone_state, name),
                    ),
                );
            }
        }
        let (sinks, description) = &self.together;
        let together = (sinks.len() >= MIN_TOGETHER)
            .then(|| json!({"sinks": sinks, "description": description}));
        json!({"nodes": nodes, "together": together})
    }
}

struct Note {
    words: String,
    trouble: bool,
}

impl Note {
    fn none() -> Note {
        Note {
            words: String::new(),
            trouble: false,
        }
    }

    fn asks(words: String) -> Note {
        Note {
            words,
            trouble: false,
        }
    }

    fn trouble(words: String) -> Note {
        Note {
            words,
            trouble: true,
        }
    }
}

pub(super) async fn read(service: &Service) -> Result<Sound, CallError> {
    let rows = service.sound().await?;
    Ok(Sound::new(rows, service.together().await?))
}

pub(super) async fn set_together(
    service: &Service,
    sinks: &[String],
    description: &str,
) -> Result<Sound, CallError> {
    service.set_together(sinks, description).await?;
    read(service).await
}

pub(super) fn picked(args: &Value) -> Result<(Vec<String>, String), CmdError> {
    let sinks: Option<Vec<String>> =
        args.get("sinks")
            .and_then(Value::as_array)
            .and_then(|picked| {
                picked
                    .iter()
                    .map(|s| s.as_str().map(String::from))
                    .collect()
            });
    let description = args.get("description").and_then(Value::as_str);
    match (sinks, description) {
        (Some(sinks), Some(description)) => Ok((sinks, description.to_string())),
        _ => Err(CmdError::bad_request(
            "sinks: a list of node names, description: text".into(),
        )),
    }
}

fn node(kind: &str, device: &str, name: &str, note: &Note) -> Value {
    json!({"kind": kind, "device": device, "name": name, "note": note.words, "trouble": note.trouble})
}

fn speaker_note(state: &str, name: &str) -> Note {
    match state {
        "allow" => Note::asks(format!("Tap Allow on {name}")),
        _ => Note::none(),
    }
}

fn microphone_note(state: &str, name: &str) -> Note {
    match state {
        "allow" => Note::asks(format!("Tap Allow on {name}")),
        "starting" => Note::asks(format!("Starting the microphone on {name}")),
        "busy" => Note::trouble(format!("Microphone in use by another app on {name}")),
        "denied" => Note::trouble(format!(
            "Can't use the microphone: allow it in the app on {name}"
        )),
        _ => Note::none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(speaker_state: &str, microphone_state: &str) -> Row {
        (
            "key-a".into(),
            "Tab".into(),
            "mars-link.speaker.KEYA".into(),
            speaker_state.into(),
            "mars-link.microphone.KEYA".into(),
            microphone_state.into(),
        )
    }

    #[test]
    fn each_state_that_needs_the_person_says_what_to_do_on_the_device() {
        let shown = |s: &str, m: &str| Sound::new(vec![row(s, m)], (vec![], String::new())).json();
        let allow = shown("allow", "allow");
        assert_eq!(
            allow["nodes"]["mars-link.speaker.KEYA"]["note"],
            "Tap Allow on Tab"
        );
        assert_eq!(
            allow["nodes"]["mars-link.microphone.KEYA"]["note"],
            "Tap Allow on Tab"
        );
        let trouble = shown("playing", "busy");
        assert_eq!(trouble["nodes"]["mars-link.speaker.KEYA"]["note"], "");
        assert_eq!(
            trouble["nodes"]["mars-link.microphone.KEYA"]["note"],
            "Microphone in use by another app on Tab"
        );
        assert_eq!(
            trouble["nodes"]["mars-link.microphone.KEYA"]["trouble"],
            true
        );
        let denied = shown("ready", "denied");
        assert_eq!(
            denied["nodes"]["mars-link.microphone.KEYA"]["note"],
            "Can't use the microphone: allow it in the app on Tab"
        );
    }

    #[test]
    fn a_state_without_a_node_lists_nothing_and_fewer_than_two_sinks_is_no_together() {
        let mut no_nodes = row("off", "off");
        no_nodes.2.clear();
        no_nodes.4.clear();
        let shown = Sound::new(vec![no_nodes], (vec!["a".into()], "A".into())).json();
        assert_eq!(shown, json!({"nodes": {}, "together": null}));
        let both = Sound::new(vec![], (vec!["a".into(), "b".into()], "A + B".into())).json();
        assert_eq!(
            both["together"],
            json!({"sinks": ["a", "b"], "description": "A + B"})
        );
    }
}
