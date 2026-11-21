mod fingerprint;
mod pam;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use self::fingerprint::Reading;
use self::pam::Verdict;
use crate::hub::Shown;
use crate::mailbox::Cmd;
use crate::mailbox::CmdError;
use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::Module;

const SERVICE: &str = "mars-lock";
const CONFIG_DIR: &str = "MARS_PAM_DIR";
const UNLOCK_PROMPT: &str = "unlock";
const CHECK_LIMIT: Duration = Duration::from_mins(1);
const REFUSED: &str = "Authentication failed";
const NO_MATCH: &str = "Fingerprint did not match";
const RESTED: &str = "Fingerprint auth disabled (too many failed attempts)";

pub(super) struct Lock;

impl Module for Lock {
    fn id(&self) -> &'static str {
        "lock"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("lock".into(), Kind::State),
            ("lock.events".into(), Kind::Events),
        ]
    }

    fn timeout(&self, _verb: &str) -> Option<Duration> {
        Some(CHECK_LIMIT)
    }

    fn latest_key(&self, _verb: &str, _args: &Value) -> Option<String> {
        None
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { run(ctx).await })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Finger {
    Off,
    Observing,
    Waiting,
    Rested,
    NoReader,
    NoPrints,
}

impl Finger {
    fn as_str(self) -> &'static str {
        match self {
            Finger::Off => "off",
            Finger::Observing => "observing",
            Finger::Waiting => "waiting",
            Finger::Rested => "rested",
            Finger::NoReader => "none",
            Finger::NoPrints => "no-prints",
        }
    }
}

struct LockState {
    checking: bool,
    finger: Finger,
}

impl LockState {
    fn to_json(&self) -> Value {
        json!({ "ready": true, "checking": self.checking, "fingerprint": self.finger.as_str() })
    }
}

fn user_name() -> Option<String> {
    if let Ok(name) = env::var("USER")
        && !name.is_empty()
    {
        return Some(name);
    }
    let uid = rustix::process::getuid().as_raw().to_string();
    fs::read_to_string("/etc/passwd")
        .ok()?
        .lines()
        .find_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?;
            (fields.nth(1)? == uid).then(|| name.to_string())
        })
}

fn refusal(notes: &[String]) -> CmdError {
    let said = notes.join(" ");
    CmdError::new(
        "refused",
        if said.trim().is_empty() {
            REFUSED.to_string()
        } else {
            said
        },
    )
}

fn secret_of(cmd: &Cmd) -> Result<String, CmdError> {
    match cmd.args.get("secret").and_then(Value::as_str) {
        Some(secret) if !secret.is_empty() => Ok(secret.to_string()),
        _ => Err(CmdError::bad_request(
            "lock.check needs a non-empty secret".into(),
        )),
    }
}

fn check(ctx: &Ctx, cmd: Cmd, state: &mut LockState, finished: &UnboundedSender<()>) {
    if cmd.verb != "lock.check" {
        cmd.reply
            .err(CmdError::unknown(format!("no command {}", cmd.verb)));
        return;
    }
    if let Err(error) = ctx.acting() {
        cmd.reply.err(error);
        return;
    }
    if state.checking {
        cmd.reply.err(CmdError::new(
            "busy",
            "a password is already being checked".into(),
        ));
        return;
    }
    let secret = match secret_of(&cmd) {
        Ok(secret) => secret,
        Err(error) => {
            cmd.reply.err(error);
            return;
        }
    };
    let Some(user) = user_name() else {
        cmd.reply
            .err(CmdError::unavailable("no user name for this uid".into()));
        return;
    };
    state.checking = true;
    let config_dir = env::var_os(CONFIG_DIR).map(PathBuf::from);
    let finished = finished.clone();
    ctx.spawn(async move {
        let checked = tokio::task::spawn_blocking(move || {
            pam::authenticate(SERVICE, &user, &secret, config_dir.as_deref())
        })
        .await;
        let answer = match checked {
            Ok(Ok(Verdict::Accepted)) => Ok(json!({})),
            Ok(Ok(Verdict::Refused { notes })) => Err(refusal(&notes)),
            Ok(Err(error)) => Err(CmdError::unavailable(error.to_string())),
            Err(error) => Err(CmdError::unavailable(format!("the check stopped: {error}"))),
        };
        cmd.reply.send(answer);
        crate::util::send_if_listening(&finished, ());
    });
}

fn prompt_shown(shown: &watch::Receiver<Shown>) -> bool {
    shown.borrow().contains(UNLOCK_PROMPT)
}

struct Reader {
    readings: UnboundedSender<Reading>,
    task: Option<JoinHandle<()>>,
}

impl Reader {
    fn follow(&mut self, ctx: &Ctx, wanted: bool, state: &mut LockState) {
        if wanted == self.task.is_some() {
            return;
        }
        if !wanted {
            if let Some(task) = self.task.take() {
                task.abort();
            }
            state.finger = Finger::Off;
            return;
        }
        if ctx.acting().is_err() {
            state.finger = Finger::Observing;
            return;
        }
        self.task = Some(ctx.spawn(fingerprint::watch(self.readings.clone())));
    }
}

fn heard(ctx: &Ctx, reading: Reading, state: &mut LockState) {
    match reading {
        Reading::Waiting => state.finger = Finger::Waiting,
        Reading::Matched => {
            state.finger = Finger::Off;
            ctx.event("lock.events", "lock.matched", json!({}));
        }
        Reading::Missed => ctx.event("lock.events", "lock.missed", json!({ "message": NO_MATCH })),
        Reading::Rested => {
            state.finger = Finger::Rested;
            ctx.event("lock.events", "lock.missed", json!({ "message": RESTED }));
        }
        Reading::NoReader => state.finger = Finger::NoReader,
        Reading::NoPrints => state.finger = Finger::NoPrints,
    }
}

async fn run(ctx: Ctx) -> anyhow::Result<()> {
    let (readings_tx, mut readings) = mpsc::unbounded_channel();
    let (finished_tx, mut finished) = mpsc::unbounded_channel();
    let mut shown = ctx.shown();
    let mut state = LockState {
        checking: false,
        finger: Finger::Off,
    };
    let mut reader = Reader {
        readings: readings_tx,
        task: None,
    };
    reader.follow(&ctx, prompt_shown(&shown), &mut state);
    ctx.state("lock", state.to_json());
    loop {
        tokio::select! {
            changed = shown.changed() => {
                changed?;
                reader.follow(&ctx, prompt_shown(&shown), &mut state);
            }
            Some(reading) = readings.recv() => heard(&ctx, reading, &mut state),
            Some(()) = finished.recv() => state.checking = false,
            cmd = ctx.cmd() => check(&ctx, cmd, &mut state, &finished_tx),
        }
        ctx.state("lock", state.to_json());
    }
}
