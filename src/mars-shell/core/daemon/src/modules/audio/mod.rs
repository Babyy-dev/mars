#[cfg(test)]
mod app_tests;
mod cbrt;
mod effects;
mod endpoints;
#[cfg(test)]
mod goldens;
mod mixer;
mod pod;
mod pw;
mod tool;
mod view;
mod wire;

use std::path::PathBuf;
use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::{Value, json};
use tokio::time::{self, Instant};

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::util::{self, desktop};
use effects::{Defaults, Tuner};
use endpoints::Endpoint;
use mixer::Mixer;
use view::Status;

const RETRY_AFTER_FAILED_CONNECT: Duration = Duration::from_secs(5);
const RECONNECT_AFTER_LOST: Duration = Duration::from_secs(1);
const LIST_TOPICS: [&str; 4] = [
    "audio.sinks",
    "audio.sources",
    "audio.streams",
    "audio.recording",
];

pub(super) struct Audio;

impl Module for Audio {
    fn id(&self) -> &'static str {
        "audio"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("audio".into(), Kind::State),
            ("audio.sinks".into(), Kind::List),
            ("audio.sources".into(), Kind::List),
            ("audio.streams".into(), Kind::List),
            ("audio.recording".into(), Kind::List),
            ("audio.effects".into(), Kind::State),
        ]
    }

    fn latest_key(&self, verb: &str, args: &Value) -> Option<String> {
        if effects::is_effects_verb(verb) {
            return Some(format!("{verb} {} {}", args["device"], args["path"]));
        }
        Some(verb.to_string())
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { run(ctx).await })
    }
}

struct DesktopFiles {
    dirs: Vec<PathBuf>,
    languages: Vec<String>,
}

impl DesktopFiles {
    fn icon(&self, desktop_id: &str) -> Option<String> {
        desktop::find(&[desktop_id.to_string()], &self.dirs, &self.languages)
            .and_then(|app| app.icon)
    }
}

fn publish_not_ready(ctx: &Ctx, status: Status) {
    ctx.state("audio", view::state(&endpoints::Read::default(), status));
    for topic in LIST_TOPICS {
        ctx.list(topic, Vec::new());
    }
}

fn stream_icons(desktop_files: &DesktopFiles, stream: &Endpoint) -> Vec<String> {
    let label = stream.label.to_lowercase();
    let names: Vec<&str> = [stream.icon_name.as_str(), stream.app_id.as_str(), &label]
        .into_iter()
        .filter(|n| !n.is_empty())
        .collect();
    let mut icons: Vec<String> = names.iter().map(ToString::to_string).collect();
    let as_named = names.iter().map(|n| format!("{n}.desktop"));
    let without_bin = names
        .iter()
        .map(|n| format!("{}.desktop", n.strip_suffix("-bin").unwrap_or(n)));
    let desktop_icon = as_named
        .chain(without_bin)
        .find_map(|id| desktop_files.icon(&id));
    if let Some(icon) = desktop_icon
        && !icons.contains(&icon)
    {
        icons.push(icon);
    }
    icons
}

fn publish(ctx: &Ctx, desktop_files: &DesktopFiles, read: &endpoints::Read) {
    ctx.list("audio.sinks", view::devices(&read.sinks, read.default_sink));
    ctx.list(
        "audio.sources",
        view::devices(&read.sources, read.default_source),
    );
    let icons = |e: &Endpoint| stream_icons(desktop_files, e);
    ctx.list("audio.streams", view::streams(&read.streams, &icons));
    ctx.list("audio.recording", view::streams(&read.recordings, &icons));
    ctx.state("audio", view::state(read, Status::Ready));
}

fn reply_while_missing(ctx: &Ctx, cmd: Cmd) {
    let result = match cmd.verb.as_str() {
        verb if mixer::is_mixer_verb(verb) || effects::is_effects_verb(verb) => ctx
            .acting()
            .and_then(|()| Err(CmdError::unavailable("PipeWire isn't there".into()))),
        other => Err(CmdError::unknown(format!("no command {other}"))),
    };
    cmd.reply.send(result);
}

struct Connected<'a> {
    desktop_files: &'a DesktopFiles,
    reader: &'a mut pw::Reader,
    mixer: Mixer,
    tuner: &'a mut Tuner,
}

impl Connected<'_> {
    fn publish(&mut self, ctx: &Ctx) -> endpoints::Read {
        let read = self.mixer.read(&self.reader.model);
        publish(ctx, self.desktop_files, &read);
        read
    }

    async fn follow_defaults(&mut self, ctx: &Ctx, read: &endpoints::Read) {
        if ctx.acting().is_ok() {
            let defaults = Defaults {
                output: name_of(&read.sinks, read.default_sink),
                input: name_of(&read.sources, read.default_source),
            };
            self.tuner.follow(defaults, &self.reader.model).await;
        }
        let devices: Vec<&Endpoint> = read.sinks.iter().chain(&read.sources).collect();
        let effects = self.tuner.state(&devices, &self.reader.model);
        ctx.state("audio.effects", effects);
    }

    async fn publish_and_follow(&mut self, ctx: &Ctx) {
        let read = self.publish(ctx);
        self.follow_defaults(ctx, &read).await;
    }

    async fn lower_to_loudest(&mut self, verb: &str, args: &Value) {
        let loud_turned_off = args.get("loud").and_then(Value::as_bool) == Some(false);
        if verb != "audio.effects.output" || !loud_turned_off {
            return;
        }
        let Some(device) = args.get("device").and_then(Value::as_str) else {
            return;
        };
        let loudest = self.tuner.loudest(device);
        if let Err(e) = self.mixer.cap(&self.reader.model, device, loudest).await {
            log::warn!("audio: lowering {device} to {loudest}: {}", e.msg);
        }
    }

    async fn reply(&mut self, ctx: &Ctx, cmd: Cmd) {
        let effects = effects::is_effects_verb(&cmd.verb);
        if !(mixer::is_mixer_verb(&cmd.verb) || effects) {
            return reply_while_missing(ctx, cmd);
        }
        if let Err(denied) = ctx.acting() {
            return cmd.reply.err(denied);
        }
        if effects {
            let answer = self
                .tuner
                .command(&cmd.verb, &cmd.args, &self.reader.model)
                .await
                .map(|()| json!({}));
            if answer.is_ok() {
                self.lower_to_loudest(&cmd.verb, &cmd.args).await;
                self.publish_and_follow(ctx).await;
            }
            return cmd.reply.send(answer);
        }
        let tuner = &*self.tuner;
        let answer = self
            .mixer
            .command(&cmd.verb, &cmd.args, &self.reader.model, |device| {
                tuner.loudest(device)
            })
            .await;
        if answer.is_ok() {
            self.publish(ctx);
        }
        cmd.reply.send(answer);
    }
}

fn name_of(items: &[Endpoint], default: Option<u32>) -> Option<&str> {
    items
        .iter()
        .find(|e| Some(e.id) == default)
        .map(|e| e.name.as_str())
}

async fn run(ctx: Ctx) -> anyhow::Result<()> {
    let desktop_files = DesktopFiles {
        dirs: desktop::data_dirs(),
        languages: desktop::languages(),
    };
    let mut tuner = Tuner::load();
    loop {
        publish_not_ready(&ctx, Status::Connecting);
        let mut reader = match pw::Reader::connect().await {
            Ok(reader) => reader,
            Err(e) => {
                log::info!(
                    "no PipeWire ({}): {e}; trying again in {} s",
                    pw::socket_path().display(),
                    RETRY_AFTER_FAILED_CONNECT.as_secs()
                );
                publish_not_ready(&ctx, Status::Missing);
                wait(&ctx, RETRY_AFTER_FAILED_CONNECT).await;
                continue;
            }
        };
        let mut connected = Connected {
            desktop_files: &desktop_files,
            reader: &mut reader,
            mixer: Mixer::default(),
            tuner: &mut tuner,
        };
        let lost_because = read_until_lost(&ctx, &mut connected).await;
        log::info!(
            "PipeWire went away ({lost_because}); connecting again in {} s",
            RECONNECT_AFTER_LOST.as_secs()
        );
        publish_not_ready(&ctx, Status::Missing);
        wait(&ctx, RECONNECT_AFTER_LOST).await;
    }
}

async fn read_until_lost(ctx: &Ctx, connected: &mut Connected<'_>) -> std::io::Error {
    let mut was_ready = false;
    loop {
        tokio::select! {
            step = connected.reader.step() => match step {
                Ok(changed) => {
                    let ready = connected.reader.ready();
                    if ready && (changed || !was_ready) {
                        connected.publish_and_follow(ctx).await;
                    }
                    was_ready = ready;
                }
                Err(e) => return e,
            },
            cmd = ctx.cmd(), if connected.reader.ready() => connected.reply(ctx, cmd).await,
            () = util::sleep_until(connected.mixer.settles_at()) => {
                connected.publish(ctx);
            }
            () = util::sleep_until(connected.tuner.retires_at()) => {
                connected.publish_and_follow(ctx).await;
            }
        }
    }
}

async fn wait(ctx: &Ctx, duration: Duration) {
    let end = Instant::now() + duration;
    loop {
        tokio::select! {
            () = time::sleep_until(end) => return,
            cmd = ctx.cmd() => reply_while_missing(ctx, cmd),
        }
    }
}
