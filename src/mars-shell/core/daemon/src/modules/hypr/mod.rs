mod bindings;
mod commands;
mod gesture;
#[cfg(test)]
mod goldens;
mod key_combo;
mod overview;
mod rows;
pub(super) mod socket;

use std::collections::BTreeSet;
use std::str;
use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::Value;
use tokio::io::BufReader;
use tokio::net::UnixStream;

use crate::mailbox::Cmd;
use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::Module;
use crate::util::lines::read_line;

pub(super) use key_combo::KeyCombo;
pub(super) use socket::query;

const RECONNECT_AFTER: Duration = Duration::from_secs(2);
const EVENT_BUFFER_BYTES: usize = 16 * 1024;

const LAYOUT_EVENTS: &[&str] = &[
    "workspace",
    "workspacev2",
    "focusedmon",
    "focusedmonv2",
    "createworkspace",
    "createworkspacev2",
    "destroyworkspace",
    "destroyworkspacev2",
    "moveworkspace",
    "moveworkspacev2",
    "renameworkspace",
    "openwindow",
    "closewindow",
    "movewindow",
    "movewindowv2",
    "monitoradded",
    "monitoraddedv2",
    "monitorremoved",
    "monitorremovedv2",
    "configreloaded",
];

const ACTIVE_WINDOW_EVENTS: &[&str] = &[
    "activewindow",
    "activewindowv2",
    "fullscreen",
    "windowtitle",
    "windowtitlev2",
    "closewindow",
    "openwindow",
    "workspace",
    "workspacev2",
    "focusedmon",
    "focusedmonv2",
];

pub(super) struct Hypr;

impl Module for Hypr {
    fn id(&self) -> &'static str {
        "hypr"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("hypr.workspaces".into(), Kind::List),
            ("hypr.monitors".into(), Kind::List),
            ("hypr.active".into(), Kind::State),
            ("hypr.bar/*".into(), Kind::List),
        ]
    }

    fn latest_key(&self, verb: &str, _args: &Value) -> Option<String> {
        (verb != "hypr.move_window").then(|| verb.to_string())
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let mut last_error = String::new();
            let mut layout = Layout::default();
            loop {
                match socket::events().await {
                    Ok(stream) => {
                        last_error.clear();
                        layout.follow(&ctx, stream).await;
                        log::info!("Hyprland's event socket closed; trying again in 2 s");
                    }
                    Err(error) => {
                        let error = error.to_string();
                        if error != last_error {
                            log::warn!("Hyprland: {error}");
                            last_error = error;
                        }
                    }
                }
                let wait = tokio::time::sleep(RECONNECT_AFTER);
                tokio::pin!(wait);
                loop {
                    tokio::select! {
                        () = &mut wait => break,
                        cmd = ctx.cmd() => layout.command(&ctx, cmd),
                    }
                }
            }
        })
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Changed {
    layout: bool,
    active_window: bool,
}

impl Changed {
    const EVERYTHING: Changed = Changed {
        layout: true,
        active_window: true,
    };

    fn add_event(&mut self, line: &[u8]) {
        let name = line.split(|&b| b == b'>').next().unwrap_or_default();
        let name = str::from_utf8(name).unwrap_or("");
        self.layout |= LAYOUT_EVENTS.contains(&name);
        self.active_window |= ACTIVE_WINDOW_EVENTS.contains(&name);
    }
}

#[derive(Default)]
struct Layout {
    workspaces: Value,
    monitors: Value,
    bars: BTreeSet<String>,
}

impl Layout {
    fn command(&mut self, ctx: &Ctx, cmd: Cmd) {
        let topic = cmd
            .args
            .get("topic")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        match cmd.verb.as_str() {
            "topic.open" => {
                self.bars.insert(topic.clone());
                self.publish_bar(ctx, &topic);
            }
            "topic.close" => {
                self.bars.remove(&topic);
            }
            _ => commands::answer(ctx, cmd),
        }
    }

    fn publish_bar(&self, ctx: &Ctx, topic: &str) {
        let not_read_yet = self.monitors.is_null();
        if not_read_yet {
            return;
        }
        let Some((_, args)) = mars_core_proto::topic::split(topic) else {
            return;
        };
        let rows = rows::bar(&args[0], &self.workspaces, &self.monitors).unwrap_or_default();
        ctx.list(topic, rows);
    }

    async fn follow(&mut self, ctx: &Ctx, stream: UnixStream) {
        self.refresh(ctx, Changed::EVERYTHING).await;
        let mut events = BufReader::with_capacity(EVENT_BUFFER_BYTES, stream);
        let mut line = Vec::new();
        loop {
            tokio::select! {
                got = read_line(&mut events, &mut line) => {
                    if !matches!(got, Ok(true)) {
                        return;
                    }
                    let changed = take_arrived_events(&mut events, &mut line).await;
                    self.refresh(ctx, changed).await;
                }
                cmd = ctx.cmd() => self.command(ctx, cmd),
            }
        }
    }

    async fn refresh(&mut self, ctx: &Ctx, changed: Changed) {
        if changed.layout {
            match tokio::join!(query("workspaces"), query("monitors")) {
                (Ok(workspaces), Ok(monitors)) => {
                    ctx.list("hypr.workspaces", rows::workspaces(&workspaces));
                    ctx.list("hypr.monitors", rows::monitors(&monitors));
                    self.workspaces = workspaces;
                    self.monitors = monitors;
                    for topic in &self.bars {
                        self.publish_bar(ctx, topic);
                    }
                }
                (Err(error), _) | (_, Err(error)) => log::warn!("Hyprland: {error}"),
            }
        }
        if changed.active_window {
            match query("activewindow").await {
                Ok(window) => ctx.state("hypr.active", rows::active(&window)),
                Err(error) => log::warn!("Hyprland: {error}"),
            }
        }
    }
}

async fn take_arrived_events(events: &mut BufReader<UnixStream>, line: &mut Vec<u8>) -> Changed {
    let mut changed = Changed::default();
    loop {
        changed.add_event(line);
        line.clear();
        let whole_line_waiting = events.buffer().contains(&b'\n');
        if !whole_line_waiting || !matches!(read_line(events, line).await, Ok(true)) {
            return changed;
        }
    }
}
