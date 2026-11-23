use std::io;
use std::path::Path;

use serde_json::Value;
use tokio::process::Child;

use crate::graph;

pub const NODE_NAME: &str = "mars.microphone";
pub const INPUT_NAME: &str = "mars.microphone.input";
pub const WARM_NAME: &str = "mars.microphone.warm";
const TARGET_KEY: &str = "target.object";
const RUNNING: &str = "running";

#[derive(Debug, thiserror::Error)]
pub enum AimError {
    #[error("can't read PipeWire's objects: {0}")]
    Dump(io::Error),
    #[error("the one microphone isn't there (mars-microphone.service)")]
    Missing,
    #[error("can't aim the one microphone: {0}")]
    Metadata(io::Error),
}

pub async fn objects(pipewire_dir: Option<&Path>) -> io::Result<Vec<Value>> {
    graph::dump(pipewire_dir).await
}

#[must_use]
pub fn running(objects: &[Value], name: &str) -> bool {
    graph::node(objects, name).is_some_and(|node| node["info"]["state"] == RUNNING)
}

#[must_use]
pub fn present(objects: &[Value], name: &str) -> bool {
    graph::node(objects, name).is_some()
}

pub async fn aim(input: Option<&str>, pipewire_dir: Option<&Path>) -> Result<(), AimError> {
    let objects = objects(pipewire_dir).await.map_err(AimError::Dump)?;
    let id = graph::node(&objects, INPUT_NAME)
        .and_then(|node| node["id"].as_u64())
        .ok_or(AimError::Missing)?
        .to_string();
    graph::metadata(&["-d", &id, TARGET_KEY], pipewire_dir)
        .await
        .map_err(AimError::Metadata)?;
    if let Some(input) = input {
        graph::metadata(&[&id, TARGET_KEY, input], pipewire_dir)
            .await
            .map_err(AimError::Metadata)?;
    }
    Ok(())
}

pub fn warm(input: &str, pipewire_dir: Option<&Path>) -> io::Result<Child> {
    let mut command = graph::command("pw-cat", pipewire_dir);
    command
        .args(["--record", "--raw", "--channels", "1", "--target", input])
        .arg("--properties")
        .arg(format!("{{ node.name = \"{WARM_NAME}\" }}"))
        .arg("-")
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    graph::dies_with_parent(&mut command);
    command.spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_runs_only_in_the_running_state() {
        let objects: Vec<Value> = serde_json::from_str(
            r#"[
                {"id": 40, "type": "PipeWire:Interface:Node",
                 "info": {"state": "running", "props": {"node.name": "mars.microphone"}}},
                {"id": 41, "type": "PipeWire:Interface:Node",
                 "info": {"state": "suspended", "props": {"node.name": "mars-link.microphone.AB"}}},
                {"id": 42, "type": "PipeWire:Interface:Port",
                 "info": {"state": "running", "props": {"node.name": "mars.microphone.input"}}}
            ]"#,
        )
        .unwrap();
        assert!(running(&objects, NODE_NAME));
        assert!(!running(&objects, "mars-link.microphone.AB"));
        assert!(present(&objects, "mars-link.microphone.AB"));
        assert!(!present(&objects, INPUT_NAME));
    }
}
