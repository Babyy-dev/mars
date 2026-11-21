use std::future;
use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::time::SystemTime;

use jiff::Zoned;
use serde_json::{Value, json};
use tokio::task;

use super::capture::{self, CaptureError};
use super::capture_folder::Capture;
use super::clip::Clip;
use super::loopback_users;
use super::runner::Runner;
use crate::mailbox::CmdError;

struct Ready {
    device: PathBuf,
    file: PathBuf,
}

fn failed(error: &CaptureError) -> CmdError {
    CmdError::new("failed", error.to_string())
}

fn switch(args: &Value, key: &str) -> Result<bool, CmdError> {
    args.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| CmdError::bad_request(format!("{key}: true or false")))
}

pub(super) async fn clip_exit(clip: Option<&mut Clip>) -> io::Result<ExitStatus> {
    match clip {
        Some(clip) => clip.exited().await,
        None => future::pending().await,
    }
}

impl Runner {
    fn picture_given(&self) -> Result<(), CmdError> {
        if self.stream.switched_off {
            return Err(CmdError::unavailable(
                "the camera is switched off (Fn+F11)".into(),
            ));
        }
        if !self.stream.on {
            return Err(CmdError::unavailable("the camera isn't on".into()));
        }
        Ok(())
    }

    async fn ready_for(&self, capture: Capture) -> Result<Ready, CmdError> {
        let root = self.root.clone();
        let folder = self.captures.clone();
        let readied = task::spawn_blocking(move || {
            let device = loopback_users::loopback_device(&root);
            folder.made_and_pruned(SystemTime::now())?;
            Ok::<_, CaptureError>(device.map(|device| Ready {
                device,
                file: folder.free_path(capture, &Zoned::now()),
            }))
        });
        let ready = readied
            .await
            .map_err(|error| CmdError::new("internal", error.to_string()))?
            .map_err(|error| failed(&error))?;
        ready.ok_or_else(|| CmdError::unavailable("the camera's device isn't there".into()))
    }

    pub(super) async fn snapped(&mut self) -> Result<Value, CmdError> {
        self.picture_given()?;
        let ready = self.ready_for(Capture::Photo).await?;
        capture::still_taken(&ready.device, &ready.file)
            .await
            .map_err(|error| failed(&error))?;
        Ok(json!({"path": ready.file}))
    }

    pub(super) async fn recorded(&mut self, args: &Value) -> Result<Value, CmdError> {
        if switch(args, "on")? {
            self.clip_started().await
        } else {
            self.clip_ended(switch(args, "keep")?).await
        }
    }

    async fn clip_started(&mut self) -> Result<Value, CmdError> {
        if self.clip.is_some() {
            return Err(CmdError::new("busy", "a clip is already recording".into()));
        }
        self.picture_given()?;
        if !self.stream.preview {
            return Err(CmdError::unavailable("the viewfinder isn't open".into()));
        }
        let ready = self.ready_for(Capture::Video).await?;
        let clip = Clip::start(&ready.device, ready.file).map_err(|error| failed(&error))?;
        self.clip = Some(clip);
        self.publish();
        Ok(json!({}))
    }

    async fn clip_ended(&mut self, keep: bool) -> Result<Value, CmdError> {
        let clip = self
            .clip
            .take()
            .ok_or_else(|| CmdError::not_found("no clip is recording".into()))?;
        if !keep {
            clip.discarded().await;
            self.publish();
            return Ok(json!({}));
        }
        let finished = clip.finished().await;
        self.publish();
        let video = finished.map_err(|error| failed(&error))?;
        Ok(json!({"path": video}))
    }

    pub(super) async fn clip_dropped_unless_watched(&mut self) {
        if self.stream.on && self.stream.preview {
            return;
        }
        if let Some(clip) = self.clip.take() {
            log::info!("camera: the viewfinder closed; the clip is dropped");
            clip.discarded().await;
        }
    }

    pub(super) async fn clip_ended_itself(&mut self, exit: io::Result<ExitStatus>) {
        let Some(clip) = self.clip.take() else {
            return;
        };
        match exit {
            Ok(status) => {
                let words = clip.ended_itself(status).await;
                log::warn!("camera: the clip stopped by itself: {words}");
            }
            Err(error) => {
                log::warn!("camera: waiting for the clip: {error}");
                clip.discarded().await;
            }
        }
        self.publish();
    }
}
