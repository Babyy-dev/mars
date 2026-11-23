mod acting;
mod free_space;
mod holders;
mod row;
mod shares;
mod udisks;

use std::collections::BTreeSet;
use std::future;

use futures_util::StreamExt;
use mars_core_proto::Kind;
use serde_json::Value;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::Instant;
use zbus::{Connection, MatchRule, MessageStream};

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::options::Profile;
use crate::util::objmgr::{self, Update};
use crate::util::{send_if_listening, sleep_until};
use acting::{Asking, Verb};
use free_space::FreeSpace;
use row::Row;
use shares::Login;

pub(super) struct Drives;

const FAMILY: &str = "drives.list/*";
const MOUNT_TRACKER: &str = "org.gtk.vfs.MountTracker";
const SHARE_SIGNAL_QUEUE: usize = 16;

impl Module for Drives {
    fn id(&self) -> &'static str {
        "drives"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![(FAMILY.to_string(), Kind::List)]
    }

    fn latest_key(&self, _verb: &str, _args: &Value) -> Option<String> {
        None
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { Serving::new(ctx).run().await })
    }
}

enum Done {
    Free { path: String, free: Option<u64> },
    Shares(Vec<Row>),
    SharesMoved,
}

struct Watch {
    system: Connection,
    udisks: UnboundedReceiver<Update>,
    share_changes: Option<MessageStream>,
}

async fn share_changes() -> zbus::Result<MessageStream> {
    let session = Connection::session().await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(MOUNT_TRACKER)?
        .build();
    MessageStream::for_match_rule(rule, &session, Some(SHARE_SIGNAL_QUEUE)).await
}

async fn started_watch() -> zbus::Result<Watch> {
    let system = objmgr::system_bus().await?;
    let udisks = objmgr::mirror_at(system.clone(), udisks::UDISKS, udisks::UDISKS_ROOT).await?;
    let share_changes = share_changes()
        .await
        .inspect_err(|error| log::info!("drives: no share changes from gvfs: {error}"))
        .ok();
    Ok(Watch {
        system,
        udisks,
        share_changes,
    })
}

enum LocalDrives {
    Waiting,
    Answered(Update),
}

enum Heard {
    Udisks(Option<Update>),
    SharesMoved,
}

async fn next_share_change(changes: Option<&mut MessageStream>) {
    let Some(changes) = changes else {
        return future::pending().await;
    };
    if changes.next().await.is_none() {
        future::pending::<()>().await;
    }
}

async fn heard(watch: Option<&mut Watch>) -> Heard {
    let Some(watch) = watch else {
        return future::pending().await;
    };
    tokio::select! {
        update = watch.udisks.recv() => Heard::Udisks(update),
        () = next_share_change(watch.share_changes.as_mut()) => Heard::SharesMoved,
    }
}

struct Serving {
    ctx: Ctx,
    topics: BTreeSet<String>,
    watch: Option<Watch>,
    local: LocalDrives,
    shares: Vec<Row>,
    free: FreeSpace,
    done: UnboundedSender<Done>,
    finished: UnboundedReceiver<Done>,
}

impl Serving {
    fn new(ctx: Ctx) -> Serving {
        let (done, finished) = mpsc::unbounded_channel();
        Serving {
            ctx,
            topics: BTreeSet::new(),
            watch: None,
            local: LocalDrives::Waiting,
            shares: Vec::new(),
            free: FreeSpace::default(),
            done,
            finished,
        }
    }

    async fn run(mut self) -> anyhow::Result<()> {
        loop {
            tokio::select! {
                cmd = self.ctx.cmd() => self.answer(cmd).await,
                heard = heard(self.watch.as_mut()) => match heard {
                    Heard::Udisks(update) => self.udisks_changed(update),
                    Heard::SharesMoved => self.read_shares(),
                },
                Some(done) = self.finished.recv() => self.finished(done),
                () = sleep_until(self.free.next_stuck(Instant::now())) => self.publish(),
            }
        }
    }

    async fn answer(&mut self, cmd: Cmd) {
        match cmd.verb.as_str() {
            "topic.open" => self.open(&cmd.args).await,
            "topic.close" => self.close(&cmd.args).await,
            "drives.mount" => self.act(cmd, Verb::Mount),
            "drives.unmount" => self.act(cmd, Verb::Unmount),
            "drives.eject" => self.act(cmd, Verb::Eject),
            "drives.connect" => self.connect(cmd),
            "drives.disconnect" => self.disconnect(cmd),
            verb => {
                let refusal = CmdError::unknown(format!("no command {verb}"));
                cmd.reply.err(refusal);
            }
        }
    }

    async fn open(&mut self, args: &Value) {
        let Some(topic) = args["topic"].as_str() else {
            return;
        };
        if self.topics.is_empty() {
            self.watch = started_watch()
                .await
                .inspect_err(|error| log::warn!("drives: no UDisks2 on the system bus: {error}"))
                .ok();
            if self.watch.is_none() {
                self.local = LocalDrives::Answered(None);
            }
            self.read_shares();
        }
        self.topics.insert(topic.to_string());
        self.publish();
    }

    async fn close(&mut self, args: &Value) {
        let Some(topic) = args["topic"].as_str() else {
            return;
        };
        self.topics.remove(topic);
        if !self.topics.is_empty() {
            return;
        }
        self.local = LocalDrives::Waiting;
        self.shares.clear();
        self.free = FreeSpace::default();
        if let Some(watch) = self.watch.take()
            && let Err(error) = watch.system.close().await
        {
            log::debug!("drives: the system bus was closed already: {error}");
        }
    }

    fn udisks_changed(&mut self, update: Option<Update>) {
        let Some(objects) = update else {
            log::warn!("drives: the UDisks2 mirror ended");
            self.watch = None;
            return;
        };
        self.local = LocalDrives::Answered(objects);
        let mounted = self
            .local_rows()
            .into_iter()
            .filter_map(|row| row.path)
            .collect();
        self.free.probe(mounted, &self.done);
        self.publish();
    }

    fn read_shares(&self) {
        let done = self.done.clone();
        self.ctx.spawn(async move {
            match shares::rows().await {
                Ok(rows) => send_if_listening(&done, Done::Shares(rows)),
                Err(refused) => log::info!("drives: shares not listed: {}", refused.msg),
            }
        });
    }

    fn finished(&mut self, done: Done) {
        match done {
            Done::Free { path, free } => self.free.finished(path, free),
            Done::Shares(rows) => self.shares = rows,
            Done::SharesMoved => {
                if !self.topics.is_empty() {
                    self.read_shares();
                }
                return;
            }
        }
        self.publish();
    }

    fn local_rows(&self) -> Vec<Row> {
        match &self.local {
            LocalDrives::Answered(Some(objects)) => udisks::rows(objects),
            LocalDrives::Answered(None) | LocalDrives::Waiting => Vec::new(),
        }
    }

    fn publish(&self) {
        if self.topics.is_empty() || matches!(self.local, LocalDrives::Waiting) {
            return;
        }
        let now = Instant::now();
        let mut rows = self.local_rows();
        for row in &mut rows {
            self.free.fill(row, now);
        }
        rows.extend(self.shares.iter().cloned());
        let rows: Vec<Value> = rows.iter().map(Row::json).collect();
        for topic in &self.topics {
            self.ctx.list(topic, rows.clone());
        }
    }

    fn asking(&self) -> Asking {
        if self.ctx.opts.profile == Profile::Live {
            Asking::Allowed
        } else {
            Asking::Never
        }
    }

    fn act(&self, cmd: Cmd, verb: Verb) {
        if let Err(refused) = self.ctx.acting() {
            return cmd.reply.err(refused);
        }
        let Some(id) = cmd.args["id"].as_str().map(String::from) else {
            return cmd.reply.err(CmdError::bad_request("id is missing".into()));
        };
        let asking = self.asking();
        self.ctx.spawn(async move {
            cmd.reply.send(acting::act(verb, &id, asking).await);
        });
    }

    fn connect(&self, cmd: Cmd) {
        if let Err(refused) = self.ctx.acting() {
            return cmd.reply.err(refused);
        }
        let login: Login = match serde_json::from_value(cmd.args.clone()) {
            Ok(login) => login,
            Err(error) => return cmd.reply.err(CmdError::bad_request(error.to_string())),
        };
        let done = self.done.clone();
        self.ctx.spawn(async move {
            cmd.reply.send(shares::connect(login).await);
            send_if_listening(&done, Done::SharesMoved);
        });
    }

    fn disconnect(&self, cmd: Cmd) {
        if let Err(refused) = self.ctx.acting() {
            return cmd.reply.err(refused);
        }
        let Some(path) = cmd.args["path"].as_str().map(String::from) else {
            return cmd
                .reply
                .err(CmdError::bad_request("path is missing".into()));
        };
        let done = self.done.clone();
        self.ctx.spawn(async move {
            cmd.reply.send(shares::disconnect(&path).await);
            send_if_listening(&done, Done::SharesMoved);
        });
    }
}
