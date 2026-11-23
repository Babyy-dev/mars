use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::task::JoinSet;
use tokio::time::Instant;

use super::details::Reader;
use super::ownership::Ownership;
use super::permissions::{self, Outcome};
use super::request::{self, Request};
use super::size_walk::Totals;
use super::sizing::{Sizing, state};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::util::jobs::StopOnDrop;
use crate::util::sleep_until;

const KEPT_FOR: Duration = Duration::from_secs(30);
const DETAILS_LIMIT: Duration = Duration::from_secs(3);

enum Size {
    Walking {
        _stops: StopOnDrop,
    },
    Kept {
        totals: Totals,
        until: Option<Instant>,
    },
}

enum Done {
    Sized {
        topic: String,
        totals: Totals,
    },
    Changed {
        reply: Reply,
        result: Result<Outcome, CmdError>,
    },
    Finished,
}

pub(super) struct Serving {
    ctx: Ctx,
    sizes: HashMap<String, Size>,
    jobs: JoinSet<Done>,
}

impl Serving {
    pub(super) fn new(ctx: Ctx) -> Serving {
        Serving {
            ctx,
            sizes: HashMap::new(),
            jobs: JoinSet::new(),
        }
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        loop {
            let expiry = self.next_expiry();
            tokio::select! {
                cmd = self.ctx.cmd() => self.answer(cmd),
                Some(done) = self.jobs.join_next(), if !self.jobs.is_empty() => {
                    if let Ok(done) = done {
                        self.finished(done);
                    }
                }
                () = sleep_until(expiry) => {}
            }
            self.expire();
        }
    }

    fn next_expiry(&self) -> Option<Instant> {
        self.sizes
            .values()
            .filter_map(|size| match size {
                Size::Kept { until, .. } => *until,
                Size::Walking { .. } => None,
            })
            .min()
    }

    fn expire(&mut self) {
        let now = Instant::now();
        self.sizes.retain(|_, size| match size {
            Size::Kept {
                until: Some(until), ..
            } => *until > now,
            _ => true,
        });
    }

    fn answer(&mut self, cmd: Cmd) {
        match cmd.verb.as_str() {
            "topic.open" => self.open_topic(&cmd.args),
            "topic.close" => self.close_topic(&cmd.args),
            "props.details" => self.answer_details(cmd),
            "props.permissions" => self.act(cmd),
            verb => cmd
                .reply
                .err(CmdError::unknown(format!("no command {verb}"))),
        }
    }

    fn open_topic(&mut self, args: &Value) {
        let topic = args["topic"].as_str().unwrap_or_default().to_string();
        let roots = mars_core_proto::topic::split(&topic)
            .filter(|(family, _)| *family == "props.size")
            .and_then(|(_, parts)| parts.into_iter().next())
            .map(|joined| roots_of(&joined))
            .filter(|roots| !roots.is_empty());
        let Some(roots) = roots else {
            log::info!("props: {topic} names nothing to measure");
            return self.ctx.state(&topic, json!({"error": "failed"}));
        };
        if let Some(Size::Kept { totals, until }) = self.sizes.get_mut(&topic) {
            *until = None;
            return self.ctx.state(&topic, state(*totals, true, false));
        }
        let mut owner = StopOnDrop::default();
        let sizing = Sizing {
            topic: topic.clone(),
            roots,
            stop: owner.flag(),
            hub: self.ctx.hub.clone(),
        };
        let walking = self.jobs.spawn({
            let topic = topic.clone();
            async move {
                let totals = sizing.run().await;
                Done::Sized { topic, totals }
            }
        });
        owner.owns(walking);
        self.sizes.insert(topic, Size::Walking { _stops: owner });
    }

    fn close_topic(&mut self, args: &Value) {
        let topic = args["topic"].as_str().unwrap_or_default();
        match self.sizes.get_mut(topic) {
            Some(Size::Kept { until, .. }) => *until = Some(Instant::now() + KEPT_FOR),
            Some(Size::Walking { .. }) => {
                self.sizes.remove(topic);
            }
            None => {}
        }
    }

    fn finished(&mut self, done: Done) {
        match done {
            Done::Sized { topic, totals } => {
                if let Some(size) = self.sizes.get_mut(&topic) {
                    *size = Size::Kept {
                        totals,
                        until: None,
                    };
                }
            }
            Done::Changed { reply, result } => Serving::changed(reply, result),
            Done::Finished => {}
        }
    }

    fn answer_details(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let paths = request::paths(&args);
        self.jobs.spawn(async move {
            let answer = match paths {
                Ok(paths) => {
                    let reading = tokio::task::spawn_blocking(move || Reader::now().answer(&paths));
                    match tokio::time::timeout(DETAILS_LIMIT, reading).await {
                        Ok(Ok(answer)) => Ok(answer),
                        _ => Err(CmdError::unavailable(
                            "the file system did not answer in time".to_string(),
                        )),
                    }
                }
                Err(error) => Err(error),
            };
            reply.send(answer);
            Done::Finished
        });
    }

    fn act(&mut self, cmd: Cmd) {
        if let Err(error) = self.ctx.acting() {
            return cmd.reply.err(error);
        }
        let Cmd { args, reply, .. } = cmd;
        let request = match Request::parse(&args) {
            Ok(request) if request.recursive.is_some() => {
                return reply.err(CmdError::bad_request(
                    "recursive: a folder's contents change as a fileops.permissions job"
                        .to_string(),
                ));
            }
            Ok(request) => request,
            Err(error) => return reply.err(error),
        };
        self.jobs.spawn_blocking(move || Done::Changed {
            reply,
            result: permissions::apply(&request, &Ownership::of_this_user()),
        });
    }

    fn changed(reply: Reply, result: Result<Outcome, CmdError>) {
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(error) => return reply.err(error),
        };
        let counts = json!({
            "changed": outcome.changed,
            "skipped": outcome.skipped,
            "failed": outcome.failed,
        });
        match outcome.error {
            Some(message) if outcome.changed == 0 => {
                reply.err(CmdError::new("failed", message).with_detail(counts));
            }
            _ => reply.ok(counts),
        }
    }
}

fn roots_of(joined: &str) -> Vec<PathBuf> {
    joined
        .split('\0')
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .collect()
}
