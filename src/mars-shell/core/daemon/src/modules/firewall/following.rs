use std::collections::HashMap;
use std::future;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::task::{self, JoinError, JoinSet};
use tokio::time::Instant;

use super::root_half::{Change, FirewallState, RootHalf, Switch, WATCH};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::util::inotify::{self, Event, Inotify};
use crate::util::sleep_until;

pub(super) const TOPIC: &str = "firewall";
pub(super) const SET: &str = "firewall.set";
const QUIET: Duration = Duration::from_millis(150);
const BUSY: &str = "busy";
const INTERNAL: &str = "internal";
const CHANGED_IN_ORDER: [Switch; 2] = [Switch::Blocked, Switch::On];

enum Known {
    Unread,
    Read(FirewallState),
    Unavailable(String),
}

struct Changed {
    reply: Reply,
    outcome: Result<(), CmdError>,
    after: Result<FirewallState, CmdError>,
}

struct WatchedDir {
    descriptor: i32,
    only_file: Option<&'static str>,
}

struct ConfigWatch {
    events: Inotify,
    dirs: Vec<WatchedDir>,
}

impl ConfigWatch {
    fn of(root: &RootHalf) -> Option<ConfigWatch> {
        let events = Inotify::new()
            .inspect_err(|error| log::info!("firewall: not following its settings: {error}"))
            .ok()?;
        let dirs: Vec<WatchedDir> = WATCH
            .iter()
            .filter_map(|watched| {
                let dir = root.path(watched.dir);
                let descriptor = events
                    .add(&dir, inotify::dir_changes())
                    .inspect_err(|error| {
                        log::info!("firewall: not following {}: {error}", dir.display());
                    })
                    .ok()?;
                Some(WatchedDir {
                    descriptor,
                    only_file: watched.only_file,
                })
            })
            .collect();
        (!dirs.is_empty()).then_some(ConfigWatch { events, dirs })
    }

    fn concerns(&self, event: &Event) -> bool {
        self.dirs.iter().any(|dir| {
            dir.descriptor == event.wd
                && dir
                    .only_file
                    .is_none_or(|file| event.name_text() == Some(file))
        })
    }
}

pub(super) struct Following {
    root: Arc<RootHalf>,
    known: Known,
    config_watch: Option<ConfigWatch>,
    read_due: Option<Instant>,
    reading: JoinSet<Result<FirewallState, CmdError>>,
    changes: JoinSet<Changed>,
    changing: Vec<Switch>,
}

impl Following {
    #[must_use]
    pub(super) fn new(root: RootHalf) -> Following {
        Following {
            root: Arc::new(root),
            known: Known::Unread,
            config_watch: None,
            read_due: None,
            reading: JoinSet::new(),
            changes: JoinSet::new(),
            changing: Vec::new(),
        }
    }

    pub(super) async fn run(mut self, ctx: &Ctx) -> anyhow::Result<()> {
        let mut followed = ctx
            .hub
            .subscribed(TOPIC)
            .expect("the module declares its topic before it runs");
        self.publish(ctx);
        self.follow(*followed.borrow_and_update());
        loop {
            tokio::select! {
                changed = followed.changed() => {
                    changed?;
                    self.follow(*followed.borrow_and_update());
                }
                changed = config_changed(self.config_watch.as_ref()) => {
                    self.note_config_change(changed);
                }
                () = sleep_until(self.read_due), if self.idle() => {
                    self.read_due = None;
                    let root = Arc::clone(&self.root);
                    self.reading.spawn_blocking(move || root.state());
                }
                Some(read) = self.reading.join_next() => {
                    self.known = known_from(read.unwrap_or_else(|error| Err(internal(&error))));
                    self.publish(ctx);
                }
                Some(done) = self.changes.join_next() => self.settled(ctx, done),
                cmd = ctx.cmd() => self.answer(ctx, cmd),
            }
        }
    }

    fn idle(&self) -> bool {
        self.reading.is_empty() && self.changes.is_empty()
    }

    fn follow(&mut self, followed: bool) {
        self.config_watch = followed.then(|| ConfigWatch::of(&self.root)).flatten();
        self.read_due = followed.then(Instant::now);
    }

    fn note_config_change(&mut self, changed: io::Result<bool>) {
        let concerns_ufw = changed.unwrap_or_else(|error| {
            log::warn!("firewall: following its settings: {error}");
            self.config_watch = None;
            true
        });
        if concerns_ufw && self.changes.is_empty() {
            self.read_due.get_or_insert_with(|| Instant::now() + QUIET);
        }
    }

    fn publish(&self, ctx: &Ctx) {
        let unread = FirewallState::default();
        let (read, state, unavailable) = match &self.known {
            Known::Unread => (false, &unread, None),
            Known::Read(state) => (true, state, None),
            Known::Unavailable(why) => (true, &unread, Some(why.as_str())),
        };
        ctx.state(
            TOPIC,
            json!({
                "read": read,
                "on": state.on,
                "blocked": state.blocked,
                "allowed": state.allowed,
                "unavailable": unavailable,
                "changing": self.changing,
            }),
        );
    }

    fn answer(&mut self, ctx: &Ctx, cmd: Cmd) {
        if cmd.verb != SET {
            let error = CmdError::unknown(format!("no command {}", cmd.verb));
            return cmd.reply.err(error);
        }
        match self.steps_to_take(ctx, &cmd.args) {
            Ok(steps) if steps.is_empty() => cmd.reply.ok(json!({})),
            Ok(steps) => {
                self.changing = steps.iter().map(|step| step.switch()).collect();
                self.read_due = None;
                self.reading = JoinSet::new();
                let root = Arc::clone(&self.root);
                self.changes.spawn(change_and_read(root, steps, cmd.reply));
                self.publish(ctx);
            }
            Err(error) => cmd.reply.err(error),
        }
    }

    fn steps_to_take(&self, ctx: &Ctx, args: &Value) -> Result<Vec<Change>, CmdError> {
        ctx.acting()?;
        let wanted: HashMap<Switch, bool> = serde_json::from_value(args.clone())
            .map_err(|error| CmdError::bad_request(error.to_string()))?;
        if !self.changes.is_empty() {
            return Err(CmdError::new(BUSY, "the firewall is still changing".into()));
        }
        Ok(steps_for(&wanted))
    }

    fn settled(&mut self, ctx: &Ctx, done: Result<Changed, JoinError>) {
        self.changing.clear();
        let changed = match done {
            Ok(changed) => changed,
            Err(error) => {
                log::warn!("firewall: changing stopped: {error}");
                self.read_due = Some(Instant::now());
                self.publish(ctx);
                return;
            }
        };
        self.known = known_from(changed.after);
        self.publish(ctx);
        changed.reply.send(changed.outcome.map(|()| json!({})));
    }
}

async fn change_and_read(root: Arc<RootHalf>, steps: Vec<Change>, reply: Reply) -> Changed {
    let done = task::spawn_blocking(move || (root.change(&steps), root.state())).await;
    let (outcome, after) =
        done.unwrap_or_else(|error| (Err(internal(&error)), Err(internal(&error))));
    Changed {
        reply,
        outcome,
        after,
    }
}

fn steps_for(wanted: &HashMap<Switch, bool>) -> Vec<Change> {
    CHANGED_IN_ORDER
        .into_iter()
        .filter_map(|switch| wanted.get(&switch).map(|&value| Change::of(switch, value)))
        .collect()
}

fn known_from(read: Result<FirewallState, CmdError>) -> Known {
    match read {
        Ok(state) => Known::Read(state),
        Err(error) => Known::Unavailable(error.msg),
    }
}

fn internal(error: &JoinError) -> CmdError {
    CmdError::new(INTERNAL, error.to_string())
}

async fn config_changed(watch: Option<&ConfigWatch>) -> io::Result<bool> {
    let Some(watch) = watch else {
        return future::pending().await;
    };
    let events = watch.events.events().await?;
    Ok(events.iter().any(|event| watch.concerns(event)))
}
