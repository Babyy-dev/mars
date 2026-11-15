use std::collections::HashMap;
use std::env;

use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::history::{self, LoadError};
use super::items::Item;
use super::output;
use super::thumbnail;
use crate::mailbox::Cmd;
use crate::mailbox::CmdError;
use crate::module::Ctx;

const SHOWN_SURFACE: &str = "clipboard";

enum Step {
    Loaded(Result<Vec<Item>, LoadError>),
    Thumbnail { id: String, path: String },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HistoryState {
    Off,
    Loading,
    Ready,
    Error,
}

impl HistoryState {
    fn name(self) -> &'static str {
        match self {
            HistoryState::Off => "off",
            HistoryState::Loading => "loading",
            HistoryState::Ready => "ready",
            HistoryState::Error => "error",
        }
    }
}

pub(super) struct Picker {
    ctx: Ctx,
    open: bool,
    items: Vec<Item>,
    thumbnails: HashMap<String, String>,
    reading: Option<JoinHandle<()>>,
    steps_tx: mpsc::UnboundedSender<Step>,
    steps_rx: mpsc::UnboundedReceiver<Step>,
}

fn home() -> String {
    env::var("HOME").unwrap_or_default()
}

fn send_if_open(steps: &mpsc::UnboundedSender<Step>, step: Step) {
    steps.send(step).ok();
}

async fn read_history(steps: mpsc::UnboundedSender<Step>) {
    let loaded = history::load().await;
    let visual: Vec<Item> = loaded
        .as_ref()
        .map(|items| items.iter().filter(|i| i.has_visual()).cloned().collect())
        .unwrap_or_default();
    send_if_open(&steps, Step::Loaded(loaded));
    let mut made_any = false;
    for item in visual {
        let Some(found) = thumbnail::cached_or_made(&item).await else {
            continue;
        };
        made_any |= found.made_now;
        let path = found.path.to_string_lossy().into_owned();
        send_if_open(&steps, Step::Thumbnail { id: item.id, path });
    }
    if made_any {
        tokio::task::spawn_blocking(thumbnail::prune_cache)
            .await
            .ok();
    }
}

impl Picker {
    pub(super) fn new(ctx: Ctx) -> Picker {
        let (steps_tx, steps_rx) = mpsc::unbounded_channel();
        Picker {
            ctx,
            open: false,
            items: Vec::new(),
            thumbnails: HashMap::new(),
            reading: None,
            steps_tx,
            steps_rx,
        }
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        let mut shown_rx = self.ctx.shown();
        self.publish_state(HistoryState::Off, None);
        self.ctx.list("clipboard.items", Vec::new());
        loop {
            tokio::select! {
                changed = shown_rx.changed() => {
                    changed?;
                    let open = shown_rx.borrow().contains(SHOWN_SURFACE);
                    self.set_open(open);
                }
                Some(step) = self.steps_rx.recv() => self.take_step(step),
                cmd = self.ctx.cmd() => self.command(cmd).await,
            }
        }
    }

    fn publish_state(&self, state: HistoryState, error: Option<&str>) {
        let total = if state == HistoryState::Ready {
            self.items.len()
        } else {
            0
        };
        self.ctx.state(
            "clipboard",
            json!({"state": state.name(), "error": error, "total": total}),
        );
    }

    fn publish_items(&self) {
        let home = home();
        let rows = self
            .items
            .iter()
            .map(|item| item.json(&home, self.thumbnails.get(&item.id).map(String::as_str)))
            .collect();
        self.ctx.list("clipboard.items", rows);
    }

    fn set_open(&mut self, open: bool) {
        if open == self.open {
            return;
        }
        self.open = open;
        if let Some(reading) = self.reading.take() {
            reading.abort();
        }
        while self.steps_rx.try_recv().is_ok() {}
        self.thumbnails.clear();
        self.ctx.list("clipboard.items", Vec::new());
        if !open {
            self.publish_state(HistoryState::Off, None);
            return;
        }
        self.items.clear();
        self.publish_state(HistoryState::Loading, None);
        let steps = self.steps_tx.clone();
        self.reading = Some(self.ctx.spawn(read_history(steps)));
    }

    fn take_step(&mut self, step: Step) {
        if !self.open {
            return;
        }
        match step {
            Step::Loaded(Ok(items)) => {
                self.items = items;
                self.publish_items();
                self.publish_state(HistoryState::Ready, None);
            }
            Step::Loaded(Err(error)) => {
                self.publish_state(HistoryState::Error, Some(&error.to_string()));
            }
            Step::Thumbnail { id, path } => {
                self.thumbnails.insert(id, path);
                self.publish_items();
            }
        }
    }

    async fn command(&mut self, cmd: Cmd) {
        let reply = match cmd.verb.as_str() {
            verb @ ("clipboard.paste" | "clipboard.copy" | "clipboard.delete") => {
                match self.ctx.acting() {
                    Ok(()) => self.act(verb, &cmd.args).await,
                    Err(denied) => Err(denied),
                }
            }
            other => Err(CmdError::unknown(format!("no command {other}"))),
        };
        cmd.reply.send(reply);
    }

    async fn act(&mut self, verb: &str, args: &Value) -> Result<Value, CmdError> {
        let copied_text = args.get("text").and_then(Value::as_str);
        let done = match (verb, copied_text) {
            ("clipboard.copy", Some(text)) => output::copy_text(text).await,
            ("clipboard.paste", _) => output::paste(self.item(args)?).await,
            ("clipboard.copy", None) => output::copy(self.item(args)?).await,
            _ => {
                let id = self.item(args)?.id.clone();
                self.delete(&id).await
            }
        };
        done.map_err(|e| CmdError::new("failed", e.to_string()))?;
        Ok(json!({}))
    }

    fn item(&self, args: &Value) -> Result<&Item, CmdError> {
        let id = args.get("id").and_then(Value::as_str).ok_or_else(|| {
            CmdError::bad_request("id: an item's id (or text: what to copy)".into())
        })?;
        self.items
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(|| CmdError::not_found(format!("no item {id} in the last list")))
    }

    async fn delete(&mut self, id: &str) -> Result<(), output::OutputError> {
        if let Some(item) = self.items.iter().find(|item| item.id == id) {
            output::delete(item).await?;
        }
        self.items.retain(|kept| kept.id != id);
        self.thumbnails.remove(id);
        if self.open {
            self.publish_items();
            self.publish_state(HistoryState::Ready, None);
        }
        Ok(())
    }
}
