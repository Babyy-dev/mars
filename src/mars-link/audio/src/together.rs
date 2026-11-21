use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use rustix::process::Signal;
use rustix::process::set_parent_process_death_signal;
use serde_json::Value;
use tokio::process::Child;
use tokio::process::Command;

pub const NODE_NAME: &str = "mars-link.together";
pub const LINK_GROUP: &str = "mars-link.together";
const MEMBER_KEY: &str = "combine.on-demand-stream.";
const METADATA: &str = "default";
const PIPEWIRE_DIR: &str = "PIPEWIRE_RUNTIME_DIR";
const PIPEWIRE_REMOTE: &str = "PIPEWIRE_REMOTE";
const APPEARS_WITHIN: Duration = Duration::from_secs(5);
const LOOK_AGAIN: Duration = Duration::from_millis(100);

#[must_use]
pub fn config(description: &str) -> String {
    let name = quoted(NODE_NAME);
    let description = quoted(description);
    let group = quoted(LINK_GROUP);
    format!(
        r#"context.properties = {{
    log.level = 0
}}
context.spa-libs = {{
    audio.convert.* = audioconvert/libspa-audioconvert
    support.*       = support/libspa-support
}}
context.modules = [
    {{ name = libpipewire-module-rt args = {{ }} flags = [ ifexists nofail ] }}
    {{ name = libpipewire-module-protocol-native }}
    {{ name = libpipewire-module-client-node }}
    {{ name = libpipewire-module-adapter }}
    {{ name = libpipewire-module-metadata }}
    {{ name = libpipewire-module-combine-stream
      args = {{
        combine.mode = sink
        node.name = {name}
        node.description = {description}
        combine.latency-compensate = true
        combine.on-demand-streams = true
        combine.props = {{
            audio.position = [ FL FR ]
            mars-link.together = true
        }}
        stream.props = {{
            node.link-group = {group}
            node.dont-reconnect = true
        }}
        stream.rules = [
            {{ matches = [ {{ mars-link.together.member = "never" }} ] actions = {{ create-stream = {{ }} }} }}
        ]
      }}
    }}
]
"#
    )
}

#[must_use]
pub fn member_key(sink: &str) -> String {
    let id: String = sink
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() || letter == '-' || letter == '_' {
                letter
            } else {
                '_'
            }
        })
        .collect();
    format!("{MEMBER_KEY}{id}")
}

#[must_use]
pub fn member_value(sink: &str) -> String {
    format!(
        "{{ target.object = {} node.dont-reconnect = true }}",
        quoted(sink)
    )
}

fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for letter in text.chars() {
        if letter == '"' || letter == '\\' {
            quoted.push('\\');
        }
        quoted.push(letter);
    }
    quoted.push('"');
    quoted
}

#[derive(Debug, thiserror::Error)]
pub enum TogetherError {
    #[error("can't start PipeWire's combine stream: {0}")]
    Start(io::Error),
    #[error("the together output didn't appear")]
    NeverAppeared,
    #[error("can't read PipeWire's objects: {0}")]
    Dump(io::Error),
    #[error("can't set the together output's members: {0}")]
    Members(io::Error),
}

pub struct Together {
    child: Child,
    node_id: u64,
    members: Vec<String>,
    description: String,
    pipewire_dir: Option<PathBuf>,
}

impl Together {
    pub async fn start(
        config_path: &Path,
        description: &str,
        pipewire_dir: Option<&Path>,
    ) -> Result<Self, TogetherError> {
        if let Some(dir) = config_path.parent() {
            tokio::fs::create_dir_all(dir)
                .await
                .map_err(TogetherError::Start)?;
        }
        tokio::fs::write(config_path, config(description))
            .await
            .map_err(TogetherError::Start)?;
        let mut command = Command::new("pipewire");
        command
            .arg("-c")
            .arg(config_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .kill_on_drop(true);
        if let Some(dir) = pipewire_dir {
            command.env(PIPEWIRE_DIR, dir).env_remove(PIPEWIRE_REMOTE);
        }
        // SAFETY: the closure runs in the forked child before exec and only makes one prctl
        // call, which is async-signal-safe; it touches no memory of the parent.
        unsafe {
            command.pre_exec(|| {
                set_parent_process_death_signal(Some(Signal::TERM)).map_err(io::Error::from)
            });
        }
        let child = command.spawn().map_err(TogetherError::Start)?;
        let pid = child.id().map(u64::from);
        let node_id = appeared(pid, pipewire_dir).await?;
        Ok(Self {
            child,
            node_id,
            members: Vec::new(),
            description: description.to_owned(),
            pipewire_dir: pipewire_dir.map(Path::to_path_buf),
        })
    }

    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    pub async fn ended(&mut self) -> io::Result<std::process::ExitStatus> {
        self.child.wait().await
    }

    pub async fn set_members(&mut self, sinks: &[String]) -> Result<(), TogetherError> {
        let gone: Vec<String> = self
            .members
            .iter()
            .filter(|member| !sinks.contains(member))
            .cloned()
            .collect();
        for member in gone {
            self.metadata(&["-d", &self.node_id.to_string(), &member_key(&member)])
                .await?;
        }
        for sink in sinks {
            self.metadata(&[
                &self.node_id.to_string(),
                &member_key(sink),
                &member_value(sink),
            ])
            .await?;
        }
        self.members = sinks.to_vec();
        Ok(())
    }

    pub async fn rejoin(&mut self, sink: &str) -> Result<(), TogetherError> {
        if !self.members.iter().any(|member| member == sink) {
            return Ok(());
        }
        self.metadata(&["-d", &self.node_id.to_string(), &member_key(sink)])
            .await?;
        self.metadata(&[
            &self.node_id.to_string(),
            &member_key(sink),
            &member_value(sink),
        ])
        .await
    }

    pub async fn in_use(&self) -> Result<bool, TogetherError> {
        let objects = dump(self.pipewire_dir.as_deref()).await?;
        Ok(objects.iter().any(|object| {
            object["type"] == "PipeWire:Interface:Link"
                && object["info"]["input-node-id"].as_u64() == Some(self.node_id)
        }))
    }

    async fn metadata(&self, arguments: &[&str]) -> Result<(), TogetherError> {
        let mut command = Command::new("pw-metadata");
        command
            .args(["-n", METADATA])
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        if let Some(dir) = &self.pipewire_dir {
            command.env(PIPEWIRE_DIR, dir).env_remove(PIPEWIRE_REMOTE);
        }
        let status = command.status().await.map_err(TogetherError::Members)?;
        if status.success() {
            Ok(())
        } else {
            Err(TogetherError::Members(io::Error::other(format!(
                "pw-metadata ended with {status}"
            ))))
        }
    }
}

async fn appeared(pid: Option<u64>, pipewire_dir: Option<&Path>) -> Result<u64, TogetherError> {
    let deadline = tokio::time::Instant::now() + APPEARS_WITHIN;
    while tokio::time::Instant::now() < deadline {
        if let Some(id) = together_node(&dump(pipewire_dir).await?, pid) {
            return Ok(id);
        }
        tokio::time::sleep(LOOK_AGAIN).await;
    }
    Err(TogetherError::NeverAppeared)
}

fn together_node(objects: &[Value], pid: Option<u64>) -> Option<u64> {
    let made_by_us = |node: &Value| {
        let Some(pid) = pid else {
            return true;
        };
        let client = node["info"]["props"]["client.id"].as_u64();
        objects.iter().any(|object| {
            object["type"] == "PipeWire:Interface:Client"
                && object["id"].as_u64() == client
                && object["info"]["props"]["pipewire.sec.pid"].as_u64() == Some(pid)
        })
    };
    objects
        .iter()
        .filter(|object| object["type"] == "PipeWire:Interface:Node")
        .filter(|object| object["info"]["props"]["node.name"] == NODE_NAME)
        .find(|object| made_by_us(object))
        .and_then(|object| object["id"].as_u64())
}

async fn dump(pipewire_dir: Option<&Path>) -> Result<Vec<Value>, TogetherError> {
    let mut command = Command::new("pw-dump");
    command.stdin(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = pipewire_dir {
        command.env(PIPEWIRE_DIR, dir).env_remove(PIPEWIRE_REMOTE);
    }
    let output = command.output().await.map_err(TogetherError::Dump)?;
    serde_json::from_slice(&output.stdout)
        .map_err(|error| TogetherError::Dump(io::Error::new(io::ErrorKind::InvalidData, error)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_names_the_output_and_keeps_its_streams_in_one_group() {
        let text = config("Speakers + \"Tab\"");
        assert!(text.contains(r#"node.name = "mars-link.together""#));
        assert!(text.contains(r#"node.description = "Speakers + \"Tab\"""#));
        assert!(text.contains("combine.on-demand-streams = true"));
        assert!(text.contains("combine.latency-compensate = true"));
        assert!(text.contains(r#"node.link-group = "mars-link.together""#));
    }

    #[test]
    fn a_member_is_one_metadata_key_aimed_at_its_sink() {
        assert_eq!(
            member_key("alsa_output.pci-0000_00_1f.3.analog-stereo"),
            "combine.on-demand-stream.alsa_output_pci-0000_00_1f_3_analog-stereo"
        );
        assert_eq!(
            member_value("mars-link.speaker.ABCD1234"),
            r#"{ target.object = "mars-link.speaker.ABCD1234" node.dont-reconnect = true }"#
        );
    }

    #[test]
    fn the_together_node_is_the_one_its_process_made() {
        let objects: Vec<Value> = serde_json::from_str(
            r#"[
                {"id": 30, "type": "PipeWire:Interface:Client",
                 "info": {"props": {"pipewire.sec.pid": 1}}},
                {"id": 31, "type": "PipeWire:Interface:Client",
                 "info": {"props": {"pipewire.sec.pid": 2}}},
                {"id": 40, "type": "PipeWire:Interface:Node",
                 "info": {"props": {"node.name": "mars-link.together", "client.id": 30}}},
                {"id": 41, "type": "PipeWire:Interface:Node",
                 "info": {"props": {"node.name": "mars-link.together", "client.id": 31}}},
                {"id": 42, "type": "PipeWire:Interface:Port", "info": {"props": {}}}
            ]"#,
        )
        .unwrap();
        assert_eq!(together_node(&objects, Some(2)), Some(41));
        assert_eq!(together_node(&objects, Some(3)), None);
    }
}
