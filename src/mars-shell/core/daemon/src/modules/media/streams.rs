use std::future::{self, Future};
use std::io;
use std::mem;
use std::pin::Pin;
use std::process::Output;
use std::time::Duration;

use serde_json::Value;
use tokio::io::BufReader;
use tokio::process::{Child, ChildStdout};
use tokio::time::Instant;

use super::child;
use crate::util::lines::read_line;
use crate::util::{py, sleep_until};

const SETTLE: Duration = Duration::from_millis(120);
const STREAM_EVENT: &str = "sink-input";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stream {
    pub serial: i64,
    pub pid: u32,
    pub name: String,
}

fn number(value: &Value) -> Option<Result<i64, ()>> {
    match value {
        Value::Null => None,
        Value::String(s) if s.is_empty() => None,
        Value::String(s) => Some(py::int(s).ok_or(())),
        Value::Number(n) => n.as_i64().filter(|n| *n != 0).map(Ok),
        _ => Some(Err(())),
    }
}

fn stream_of(input: &Value) -> Option<Stream> {
    if input.get("corked").is_some_and(py::truthy) {
        return None;
    }
    let props = &input["properties"];
    let pid = number(&props["application.process.id"])
        .unwrap_or(Ok(0))
        .ok()?;
    let serial = number(&props["object.serial"])
        .or_else(|| number(&input["index"]))
        .unwrap_or(Ok(0))
        .ok()?;
    let pid = u32::try_from(pid).ok().filter(|pid| *pid != 0)?;
    let name = props["media.name"].as_str().unwrap_or("").to_string();
    Some(Stream { serial, pid, name })
}

#[must_use]
pub(super) fn parsed(listing: &[u8]) -> Option<Vec<Stream>> {
    let inputs: Vec<Value> = serde_json::from_slice(listing).ok()?;
    Some(inputs.iter().filter_map(stream_of).collect())
}

type Listing = Pin<Box<dyn Future<Output = io::Result<Output>> + Send>>;

fn listing() -> io::Result<Listing> {
    let process = child::helper("pactl")
        .args(["-f", "json", "list", "sink-inputs"])
        .spawn()?;
    Ok(Box::pin(process.wait_with_output()))
}

struct Events {
    reader: Option<BufReader<ChildStdout>>,
    line: Vec<u8>,
}

impl Events {
    async fn next_about_streams(&mut self) -> bool {
        let Some(reader) = &mut self.reader else {
            return future::pending().await;
        };
        let Ok(true) = read_line(reader, &mut self.line).await else {
            self.reader = None;
            return false;
        };
        let event = String::from_utf8_lossy(&self.line).contains(STREAM_EVENT);
        self.line.clear();
        event
    }
}

#[derive(Default)]
struct Lister {
    running: Option<Listing>,
    again: bool,
}

impl Lister {
    fn list(&mut self) {
        if self.running.is_some() {
            self.again = true;
            return;
        }
        match listing() {
            Ok(listing) => self.running = Some(listing),
            Err(e) => log::info!("media: listing the audio streams: {e}"),
        }
    }

    async fn listed(&mut self) -> Option<Vec<Stream>> {
        let Some(listing) = &mut self.running else {
            return future::pending().await;
        };
        let output = listing.await;
        self.running = None;
        if mem::take(&mut self.again) {
            self.list();
        }
        match output {
            Ok(output) => parsed(&output.stdout),
            Err(e) => {
                log::info!("media: listing the audio streams: {e}");
                None
            }
        }
    }
}

struct Watch {
    _process: Child,
    events: Events,
    settle_at: Option<Instant>,
    lister: Lister,
}

impl Watch {
    fn start() -> io::Result<Watch> {
        let mut process = child::helper("pactl").arg("subscribe").spawn()?;
        let events = Events {
            reader: process.stdout.take().map(BufReader::new),
            line: Vec::new(),
        };
        let mut lister = Lister::default();
        lister.list();
        Ok(Watch {
            _process: process,
            events,
            settle_at: None,
            lister,
        })
    }

    async fn changed_items(&mut self) -> Vec<Stream> {
        loop {
            tokio::select! {
                about_streams = self.events.next_about_streams() => {
                    if about_streams {
                        self.settle_at.get_or_insert_with(|| Instant::now() + SETTLE);
                    }
                }
                () = sleep_until(self.settle_at) => {
                    self.settle_at = None;
                    self.lister.list();
                }
                listed = self.lister.listed() => {
                    if let Some(items) = listed {
                        return items;
                    }
                }
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Streams {
    watch: Option<Watch>,
    pub items: Vec<Stream>,
}

impl Streams {
    pub(super) fn follow(&mut self, wanted: bool) -> bool {
        match (&self.watch, wanted) {
            (None, true) => {
                match Watch::start() {
                    Ok(watch) => self.watch = Some(watch),
                    Err(e) => log::info!("media: no hidden sources, pactl didn't start: {e}"),
                }
                false
            }
            (Some(_), false) => {
                self.watch = None;
                !mem::take(&mut self.items).is_empty()
            }
            _ => false,
        }
    }

    pub(super) async fn changed(&mut self) {
        let Some(watch) = &mut self.watch else {
            return future::pending().await;
        };
        loop {
            let items = watch.changed_items().await;
            if items != self.items {
                self.items = items;
                return;
            }
        }
    }
}
