use std::env;
use std::path::PathBuf;

use serde_json::{Map, Value, json};
use tokio::time::Instant;

use super::super::endpoints::Endpoint;
use super::super::pw::Model;
use super::builder::Channels;
use super::chain::{self, Chain, Direction, Wanted};
use super::graph::{self, Frame};
use super::rack::{self, EditError, Preset, Stage};
use super::response;
use super::saved::{Saved, Tuning};
use crate::mailbox::CmdError;

const VERBS: [&str; 10] = [
    "audio.effects.preset",
    "audio.effects.set",
    "audio.effects.insert",
    "audio.effects.remove",
    "audio.effects.move",
    "audio.effects.output",
    "audio.effects.save",
    "audio.effects.forget",
    "audio.effects.arrange",
    "audio.effects.bypass",
];
const MIC_BOOST_MOST_DB: f64 = 24.0;

#[derive(Clone, Copy)]
pub(in super::super) struct Defaults<'names> {
    pub output: Option<&'names str>,
    pub input: Option<&'names str>,
}

pub(in super::super) struct Tuner {
    saved_at: PathBuf,
    saved: Saved,
    output: Chain,
    input: Chain,
    bypassed: Option<u32>,
    missing: Vec<&'static str>,
    failed: Option<String>,
}

#[must_use]
pub(in super::super) fn is_effects_verb(verb: &str) -> bool {
    VERBS.contains(&verb)
}

fn sound_dir() -> PathBuf {
    env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/state"),
            PathBuf::from,
        )
        .join("mars/sound")
}

fn text_arg<'args>(args: &'args Value, key: &str) -> Result<&'args str, CmdError> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| CmdError::bad_request(format!("{key}: text")))
}

fn index_arg(args: &Value, key: &str) -> Result<usize, CmdError> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|i| usize::try_from(i).ok())
        .ok_or_else(|| CmdError::bad_request(format!("{key}: a stage's index")))
}

impl From<EditError> for CmdError {
    fn from(error: EditError) -> CmdError {
        CmdError::bad_request(error.to_string())
    }
}

fn edited_rack(stages: &[Stage], verb: &str, args: &Value) -> Result<Vec<Stage>, CmdError> {
    let value = || args.get("value").cloned().unwrap_or(Value::Null);
    let edited = match verb {
        "audio.effects.set" => rack::set(stages, text_arg(args, "path")?, value())?,
        "audio.effects.insert" => rack::insert(stages, text_arg(args, "path")?, value())?,
        "audio.effects.remove" => rack::remove(stages, text_arg(args, "path")?)?,
        "audio.effects.move" => {
            rack::reorder(stages, index_arg(args, "from")?, index_arg(args, "to")?)?
        }
        other => return Err(CmdError::unknown(format!("no command {other}"))),
    };
    Ok(edited)
}

fn with_output_settings(mut tuning: Tuning, args: &Value) -> Tuning {
    if let Some(balance) = args.get("balance").and_then(Value::as_f64) {
        tuning.balance = balance.clamp(-1.0, 1.0);
    }
    if let Some(loud) = args.get("loud").and_then(Value::as_bool) {
        tuning.loud = loud;
    }
    if let Some(boost) = args.get("boost").and_then(Value::as_f64) {
        tuning.boost = boost.clamp(0.0, MIC_BOOST_MOST_DB);
    }
    if let Some(hear) = args.get("hear").and_then(Value::as_bool) {
        tuning.hear = hear;
    }
    tuning
}

impl Tuner {
    pub(in super::super) fn load() -> Tuner {
        let dir = sound_dir();
        let saved_at = dir.join("tuning.json");
        Tuner {
            saved: Saved::load(&saved_at),
            saved_at,
            output: Chain::new(Direction::Output, &dir),
            input: Chain::new(Direction::Input, &dir),
            bypassed: None,
            missing: Vec::new(),
            failed: None,
        }
    }

    pub(in super::super) async fn command(
        &mut self,
        verb: &str,
        args: &Value,
        model: &Model,
    ) -> Result<(), CmdError> {
        match verb {
            "audio.effects.bypass" => return self.bypass(args, model).await,
            "audio.effects.forget" => {
                let name = text_arg(args, "name")?;
                if !self.saved.forget_preset(name) {
                    return Err(CmdError::not_found(format!(
                        "no preset of yours named {name}"
                    )));
                }
            }
            "audio.effects.arrange" => {
                let preset = text_arg(args, "preset")?;
                let before = args.get("before").and_then(Value::as_str);
                if !self.saved.place_preset(preset, before) {
                    return Err(CmdError::not_found(format!(
                        "no preset {preset}, or none to put it before"
                    )));
                }
            }
            "audio.effects.save" => {
                let device = text_arg(args, "device")?;
                let name = text_arg(args, "name")?.trim().to_string();
                if name.parse::<Preset>().is_ok() {
                    return Err(CmdError::bad_request(format!(
                        "{name} is a built-in preset"
                    )));
                }
                let mut tuning = self.saved.tuning(device);
                self.saved.keep_preset(name.clone(), tuning.rack.clone());
                tuning.preset = name;
                self.saved.keep(device.to_string(), tuning);
            }
            _ => {
                let device = text_arg(args, "device")?;
                let tuning = self.tuned(verb, args, self.saved.tuning(device))?;
                self.saved.keep(device.to_string(), tuning);
            }
        }
        self.saved.save(&self.saved_at).map_err(|e| {
            CmdError::new("failed", format!("saving {}: {e}", self.saved_at.display()))
        })
    }

    fn tuned(&self, verb: &str, args: &Value, tuning: Tuning) -> Result<Tuning, CmdError> {
        match verb {
            "audio.effects.preset" => {
                let preset = text_arg(args, "preset")?;
                let rack = self
                    .saved
                    .preset_rack(preset)
                    .ok_or_else(|| CmdError::not_found(format!("no preset {preset}")))?;
                Ok(Tuning {
                    preset: preset.to_string(),
                    rack,
                    ..tuning
                })
            }
            "audio.effects.output" => Ok(with_output_settings(tuning, args)),
            other => Ok(Tuning {
                rack: edited_rack(&tuning.rack, other, args)?,
                ..tuning
            }),
        }
    }

    async fn bypass(&mut self, args: &Value, model: &Model) -> Result<(), CmdError> {
        let on = args
            .get("on")
            .and_then(Value::as_bool)
            .ok_or_else(|| CmdError::bad_request("on: true or false".into()))?;
        let chain = if args.get("input").and_then(Value::as_bool) == Some(true) {
            &self.input
        } else {
            &self.output
        };
        let node = chain
            .live_node(model)
            .ok_or_else(|| CmdError::not_found("no effects are running".into()))?;
        chain::switch_off(node, on).await?;
        self.bypassed = on.then_some(node);
        Ok(())
    }

    fn wanted(&self, device: Option<&str>, direction: Direction) -> Option<Wanted> {
        let device = device?;
        let tuning = self.saved.tuning(device);
        let frame = match direction {
            Direction::Output => Frame {
                balance: tuning.balance,
                ..Frame::OUTPUT
            },
            Direction::Input => Frame {
                channels: Channels::Mono,
                balance: 0.0,
                boost_db: tuning.boost,
                heard: tuning.hear,
            },
        };
        let hear = frame.heard;
        let graph = graph::compile(&tuning.rack, frame)?;
        Some(Wanted {
            device: device.to_string(),
            graph,
            hear,
        })
    }

    pub(in super::super) async fn follow(&mut self, defaults: Defaults<'_>, model: &Model) {
        let output = self.wanted(defaults.output, Direction::Output);
        let input = self.wanted(defaults.input, Direction::Input);
        let mut missing: Vec<&'static str> = [&output, &input]
            .into_iter()
            .flatten()
            .flat_map(|w| chain::missing_plugins(&w.graph))
            .collect();
        missing.sort_unstable();
        missing.dedup();
        let usable =
            |wanted: Option<Wanted>| wanted.filter(|w| chain::missing_plugins(&w.graph).is_empty());
        let output_done = self.output.apply(usable(output), model).await;
        let input_done = self.input.apply(usable(input), model).await;
        self.missing = missing;
        self.failed = match output_done.and(input_done) {
            Ok(()) => None,
            Err(error) => {
                log::warn!("sound effects: {error}");
                Some(error.to_string())
            }
        };
    }

    fn device_state(&self, device: &str) -> Value {
        let tuning = self.saved.tuning(device);
        json!({
            "preset": tuning.preset,
            "edited": self.saved.edited(&tuning),
            "balance": tuning.balance,
            "loud": tuning.loud,
            "loudest": tuning.loudest(),
            "boost": tuning.boost,
            "hear": tuning.hear,
            "curve": response::equalizer_curve(&tuning.rack),
            "handles": response::handles(&tuning.rack),
            "transfers": response::transfers(&tuning.rack),
            "rack": tuning.rack,
        })
    }

    #[must_use]
    pub(in super::super) fn loudest(&self, device: &str) -> f64 {
        self.saved.tuning(device).loudest()
    }

    #[must_use]
    pub(in super::super) fn retires_at(&self) -> Option<Instant> {
        [self.output.retires_at(), self.input.retires_at()]
            .into_iter()
            .flatten()
            .min()
    }

    #[must_use]
    pub(in super::super) fn state(&self, devices: &[&Endpoint], model: &Model) -> Value {
        let devices: Map<String, Value> = devices
            .iter()
            .map(|device| (device.name.clone(), self.device_state(&device.name)))
            .collect();
        let running = self.output.running().map(|w| &w.device);
        let listening = self.input.running().map(|w| &w.device);
        let live_node = self.output.live_node(model);
        let live_input = self.input.live_node(model);
        json!({
            "devices": devices,
            "presets": Preset::ALL,
            "own_presets": self.saved.own_presets(),
            "preset_order": self.saved.preset_order(),
            "ranges": rack::ranges(),
            "curve_range": [response::LOWEST, response::HIGHEST],
            "transfer_range": [response::QUIETEST_IN, 0.0],
            "running": running,
            "listening": listening,
            "live": running.is_some() && live_node.is_some(),
            "bypassed": self.bypassed.is_some() && self.bypassed == live_node,
            "bypassed_input": self.bypassed.is_some() && self.bypassed == live_input,
            "listening_live": listening.is_some() && live_input.is_some(),
            "missing": self.missing,
            "failed": self.failed,
        })
    }
}
