use std::fmt::Display;
use std::path::Path;

use serde_json::{Map, Value, json};
use tokio::task;

use super::conf_file;
use super::knob::{FPS_CHOICES, Knob};
use super::picture::{self, Picture};
use super::presets::built_in_named;
use super::runner::Runner;
use crate::mailbox::{Cmd, CmdError};
use crate::modules::theme::settings_file::{
    CAMERA, CAMERA_FPS, CAMERA_MIRROR, CAMERA_ORDER, CAMERA_PRESET, CAMERA_PRESETS, CAMERA_VALUES,
    CameraSetting, Entry,
};
use crate::modules::theme::trial::{Mode, SettingsFiles};

#[derive(Clone, Copy)]
enum Verb {
    Set,
    Preset,
    Save,
    Forget,
    Arrange,
    Snap,
    Record,
}

impl Verb {
    fn named(verb: &str) -> Option<Verb> {
        Some(match verb {
            "camera.set" => Verb::Set,
            "camera.preset" => Verb::Preset,
            "camera.save" => Verb::Save,
            "camera.forget" => Verb::Forget,
            "camera.arrange" => Verb::Arrange,
            "camera.snap" => Verb::Snap,
            "camera.record" => Verb::Record,
            _ => return None,
        })
    }
}

struct TableWrite {
    table: &'static str,
    entries: Vec<(String, Entry)>,
}

fn picture_write(picture: &Picture, chosen: Option<&str>) -> TableWrite {
    let mut entries = vec![
        (CAMERA_FPS.to_string(), Entry::Integer(picture.fps)),
        (CAMERA_VALUES.to_string(), Entry::Integers(picture.values())),
    ];
    if let Some(name) = chosen {
        entries.push((CAMERA_PRESET.to_string(), Entry::Text(name.to_string())));
    }
    TableWrite {
        table: CAMERA,
        entries,
    }
}

fn order_write(order: Vec<String>) -> TableWrite {
    TableWrite {
        table: CAMERA,
        entries: vec![(CAMERA_ORDER.to_string(), Entry::Texts(order))],
    }
}

fn own_preset_write(name: &str, entry: Entry) -> TableWrite {
    TableWrite {
        table: CAMERA_PRESETS,
        entries: vec![(name.to_string(), entry)],
    }
}

fn text_arg<'args>(args: &'args Value, key: &str) -> Result<&'args str, CmdError> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| CmdError::bad_request(format!("{key}: a preset's name")))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "rounded and clamped to the knob's range first"
)]
fn knob_value(knob: Knob, number: f64) -> i64 {
    let range = knob.range();
    number.round().clamp(range.min as f64, range.max as f64) as i64
}

fn changed_values(picture: &mut Picture, values: &Map<String, Value>) -> Result<(), CmdError> {
    for (key, value) in values {
        let knob =
            Knob::named(key).ok_or_else(|| CmdError::bad_request(format!("no value {key}")))?;
        let number = value
            .as_f64()
            .ok_or_else(|| CmdError::bad_request(format!("{key}: a number")))?;
        picture.set(knob, knob_value(knob, number));
    }
    Ok(())
}

fn changed_fps(picture: &mut Picture, fps: &Value) -> Result<(), CmdError> {
    let fps = fps
        .as_i64()
        .filter(|&fps| picture::is_an_fps_choice(fps))
        .ok_or_else(|| CmdError::bad_request(format!("fps: one of {FPS_CHOICES:?}")))?;
    picture.fps = fps;
    Ok(())
}

impl Runner {
    pub(super) async fn command(&mut self, cmd: Cmd) {
        let answer = self.answer(&cmd).await;
        cmd.reply.send(answer);
    }

    async fn answer(&mut self, cmd: &Cmd) -> Result<Value, CmdError> {
        let verb = Verb::named(&cmd.verb)
            .ok_or_else(|| CmdError::unknown(format!("no command {}", cmd.verb)))?;
        self.ctx.acting()?;
        let args = &cmd.args;
        let writes = match verb {
            Verb::Snap => return self.snapped().await,
            Verb::Record => return self.recorded(args).await,
            Verb::Set => self.set(args),
            Verb::Preset => self.preset(args),
            Verb::Save => self.save(args),
            Verb::Forget => self.forget(args),
            Verb::Arrange => self.arrange(args),
        }?;
        self.written(writes).await?;
        Ok(json!({}))
    }

    fn set(&self, args: &Value) -> Result<Vec<TableWrite>, CmdError> {
        let values = args.get("values");
        let fps = args.get("fps");
        let mirror = args.get("mirror");
        if values.is_none() && fps.is_none() && mirror.is_none() {
            return Err(CmdError::bad_request("values, fps or mirror".into()));
        }
        let mut writes = Vec::new();
        if let Some(mirror) = mirror {
            let mirror = mirror
                .as_bool()
                .ok_or_else(|| CmdError::bad_request("mirror: true or false".into()))?;
            writes.push(TableWrite {
                table: CAMERA,
                entries: vec![(CAMERA_MIRROR.to_string(), Entry::Flag(mirror))],
            });
        }
        if values.is_none() && fps.is_none() {
            return Ok(writes);
        }
        let mut picture = self.picture;
        if let Some(values) = values {
            let values = values
                .as_object()
                .ok_or_else(|| CmdError::bad_request("values: an object".into()))?;
            changed_values(&mut picture, values)?;
        }
        if let Some(fps) = fps {
            changed_fps(&mut picture, fps)?;
        }
        writes.push(picture_write(&picture, None));
        Ok(writes)
    }

    fn preset(&self, args: &Value) -> Result<Vec<TableWrite>, CmdError> {
        let name = text_arg(args, "name")?;
        let preset = self
            .presets
            .named(name)
            .ok_or_else(|| CmdError::not_found(format!("no preset {name}")))?;
        Ok(vec![picture_write(&preset.picture, Some(&preset.name))])
    }

    fn save(&self, args: &Value) -> Result<Vec<TableWrite>, CmdError> {
        let name = text_arg(args, "name")?.trim();
        if name.is_empty() {
            return Err(CmdError::bad_request("name: a preset's name".into()));
        }
        if let Some(built_in) = built_in_named(name) {
            return Err(CmdError::new(
                "exists",
                format!("{built_in} is a built-in preset"),
            ));
        }
        let numbers = Entry::Integers(self.picture.values_with_fps());
        Ok(vec![
            own_preset_write(name, numbers),
            picture_write(&self.picture, Some(name)),
        ])
    }

    fn forget(&self, args: &Value) -> Result<Vec<TableWrite>, CmdError> {
        let name = text_arg(args, "name")?;
        if let Some(built_in) = built_in_named(name) {
            return Err(CmdError::bad_request(format!(
                "{built_in} is a built-in preset"
            )));
        }
        if !self.presets.is_own(name) {
            return Err(CmdError::not_found(format!(
                "no preset of yours named {name}"
            )));
        }
        let mut writes = vec![own_preset_write(name, Entry::Absent)];
        if let Some(order) = self.presets.order_without(name) {
            writes.push(order_write(order));
        }
        Ok(writes)
    }

    fn arrange(&self, args: &Value) -> Result<Vec<TableWrite>, CmdError> {
        let name = args
            .get("preset")
            .and_then(Value::as_str)
            .ok_or_else(|| CmdError::bad_request("preset: a preset's name".into()))?;
        let before = args.get("before").and_then(Value::as_str);
        let order = self.presets.order_placing(name, before).ok_or_else(|| {
            CmdError::not_found(format!("no preset {name}, or none to put it before"))
        })?;
        Ok(vec![order_write(order)])
    }

    async fn written(&mut self, writes: Vec<TableWrite>) -> Result<(), CmdError> {
        let files = self.files.clone();
        let conf = self.conf.clone();
        let setting = task::spawn_blocking(move || files_written(&files, &conf, &writes))
            .await
            .map_err(|error| CmdError::new("internal", error.to_string()))??;
        self.take_setting(&setting);
        self.publish();
        Ok(())
    }
}

fn failed(error: &dyn Display) -> CmdError {
    CmdError::new("failed", error.to_string())
}

fn files_written(
    files: &SettingsFiles,
    conf: &Path,
    writes: &[TableWrite],
) -> Result<CameraSetting, CmdError> {
    let mut settings = None;
    for write in writes {
        let entries: Vec<(&str, Entry)> = write
            .entries
            .iter()
            .map(|(key, entry)| (key.as_str(), entry.clone()))
            .collect();
        let written = files.written(Mode::Save, write.table, &entries);
        settings = Some(written.map_err(|error| failed(&error))?);
    }
    let setting = settings.expect("every command writes a table").camera;
    let picture = Picture::from_numbers(&setting.values, setting.fps);
    conf_file::written_if_changed(conf, &picture.conf_text(setting.mirror))
        .map_err(|error| failed(&format!("{}: {error}", conf.display())))?;
    Ok(setting)
}
