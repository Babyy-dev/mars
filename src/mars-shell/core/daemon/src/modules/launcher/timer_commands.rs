use std::collections::HashSet;
use std::env;
use std::io;
use std::path::PathBuf;
use std::process::Command as BlockingCommand;
use std::process::Stdio;

use jiff::tz::TimeZone;
use serde_json::Value;
use serde_json::json;
use thiserror::Error;
use tokio::process::Command;

use super::timer_file;
use super::timer_units;
use super::timer_units::Wanted;
use super::timers;
use super::timers::Pending;
use super::xdg_dir;
use crate::hub::Hub;
use crate::mailbox::CmdError;
use crate::util;

const RING_SOUND: &str = "alarm-clock-elapsed";
const CTL: &str = "mars-core-ctl";
const RING_SCRIPT: &str = r#"a=$(notify-send --wait -u critical -h boolean:suppress-sound:true -a "$1" -i alarm-symbolic -A snooze="Snooze 5 min" -- "$2" "$3"); [ "$a" = snooze ] || exit 0; shift 3; exec "$@""#;
pub(super) const VERBS: [&str; 4] = [
    "launcher.set_timer",
    "launcher.cancel_timer",
    "launcher.ring",
    "launcher.snooze",
];

#[derive(Debug, Error)]
enum TimerError {
    #[error("{program}: {source}")]
    Run {
        program: &'static str,
        source: io::Error,
    },
    #[error("{0}")]
    NotArmed(String),
    #[error("timers.json: {0}")]
    File(io::Error),
}

#[must_use]
pub(super) fn timers_file() -> PathBuf {
    xdg_dir("XDG_STATE_HOME", ".local/state").join("mars/timers.json")
}

fn text_arg<'args>(args: &'args Value, name: &str) -> Result<&'args str, CmdError> {
    args.get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| CmdError::bad_request(format!("{name}: text")))
}

fn kind_arg(args: &Value) -> Result<&str, CmdError> {
    let kind = text_arg(args, "kind")?;
    match kind {
        "timer" | "reminder" | "alarm" => Ok(kind),
        _ => Err(CmdError::bad_request(
            "kind: timer, reminder or alarm".into(),
        )),
    }
}

fn spawn_quietly(program: &'static str, args: &[String]) -> Result<(), TimerError> {
    let mut command = BlockingCommand::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    util::spawn_detached(command).map_err(|source| TimerError::Run { program, source })
}

async fn on_file<T: Send + 'static>(
    change: impl FnOnce(PathBuf) -> io::Result<T> + Send + 'static,
) -> Result<T, TimerError> {
    tokio::task::spawn_blocking(move || change(timers_file()))
        .await
        .map_err(|e| TimerError::File(io::Error::other(e)))?
        .map_err(TimerError::File)
}

#[derive(Clone)]
pub(super) struct Timekeeper {
    hub: Hub,
    core_dir: PathBuf,
    ctl: PathBuf,
    tz: TimeZone,
}

impl Timekeeper {
    #[must_use]
    pub(super) fn new(hub: Hub, core_dir: PathBuf) -> Timekeeper {
        let ctl =
            env::current_exe().map_or_else(|_| PathBuf::from(CTL), |core| core.with_file_name(CTL));
        Timekeeper {
            hub,
            core_dir,
            ctl,
            tz: TimeZone::system(),
        }
    }

    pub(super) async fn answer(&self, verb: &str, args: &Value) -> Result<Value, CmdError> {
        let done = match verb {
            "launcher.set_timer" => {
                let wanted = Wanted {
                    kind: kind_arg(args)?,
                    label: text_arg(args, "label")?,
                    length: args["length"].as_f64().unwrap_or(0.0),
                    due: args["due"].as_f64().unwrap_or(0.0),
                };
                self.add_and_arm(&wanted).await
            }
            "launcher.cancel_timer" => self.cancel(text_arg(args, "id")?).await,
            "launcher.ring" => self.ring(text_arg(args, "id")?).await,
            _ => {
                let kind = kind_arg(args)?;
                let wanted = Wanted {
                    kind,
                    label: text_arg(args, "label")?,
                    length: timer_units::snooze_length(kind),
                    due: util::now_s() + timer_units::SNOOZE_SECS,
                };
                self.add_and_arm(&wanted).await
            }
        };
        done.map(|()| json!({}))
            .map_err(|e| CmdError::new("failed", e.to_string()))
    }

    async fn add_and_arm(&self, wanted: &Wanted<'_>) -> Result<(), TimerError> {
        let entry = timer_units::new_entry(wanted, util::now_s());
        let pending =
            timers::pending_of(&entry).expect("a new entry has an id, a due time and a kind");
        on_file(move |file| timer_file::add(&file, entry)).await?;
        self.arm(&pending).await
    }

    async fn arm(&self, pending: &Pending) -> Result<(), TimerError> {
        let runs = timer_units::ring_command(
            &self.ctl,
            &self.core_dir,
            "launcher.ring",
            &json!({"id": pending.id}),
        );
        let argv = timer_units::arm_argv(pending, util::now_s(), &self.tz, &runs);
        let (program, args) = argv
            .split_first()
            .expect("arm_argv starts with systemd-run");
        let done = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|source| TimerError::Run {
                program: "systemd-run",
                source,
            })?;
        if done.status.success() {
            return Ok(());
        }
        let why = String::from_utf8_lossy(&done.stderr).trim().to_string();
        let kind = timers::kind_name(&pending.kind);
        let name = if pending.label.is_empty() {
            kind
        } else {
            &pending.label
        };
        self.hub.tell(
            "notify",
            "notify.post",
            json!({"app": kind, "summary": format!("Couldn't set {name}"), "body": why}),
        );
        Err(TimerError::NotArmed(format!("couldn't set {name}: {why}")))
    }

    async fn cancel(&self, id: &str) -> Result<(), TimerError> {
        let taken = id.to_string();
        on_file(move |file| timer_file::take(&file, &taken)).await?;
        let unit = format!("{}.timer", timer_units::unit_name(id));
        spawn_quietly("systemctl", &["--user".into(), "stop".into(), unit])
    }

    async fn ring(&self, id: &str) -> Result<(), TimerError> {
        let taken = id.to_string();
        let entry = on_file(move |file| timer_file::take(&file, &taken)).await?;
        let Some(pending) = entry.as_ref().and_then(timers::pending_of) else {
            return Ok(());
        };
        let ringing = timer_units::ringing(&pending, util::now_s(), &self.tz);
        if !self
            .hub
            .tell("sounds", "sounds.play", json!({"event": RING_SOUND}))
        {
            log::info!("launcher: no sounds module to ring with");
        }
        let snooze = timer_units::ring_command(
            &self.ctl,
            &self.core_dir,
            "launcher.snooze",
            &json!({"kind": pending.kind, "label": pending.label}),
        );
        let mut script: Vec<String> = vec![
            "-c".into(),
            RING_SCRIPT.into(),
            "ring".into(),
            ringing.kind.into(),
            ringing.name,
            ringing.body,
        ];
        script.extend(snooze);
        spawn_quietly("sh", &script)
    }

    pub(super) async fn rearm(&self) {
        let pending = tokio::task::spawn_blocking(|| timers::load(&timers_file()))
            .await
            .unwrap_or_default();
        if pending.is_empty() {
            return;
        }
        let alive = match alive_units().await {
            Ok(alive) => alive,
            Err(error) => {
                log::warn!("launcher: listing the timers: {error}");
                return;
            }
        };
        for timer in pending {
            let unit = format!("{}.timer", timer_units::unit_name(&timer.id));
            if alive.contains(&unit) {
                continue;
            }
            if let Err(error) = self.arm(&timer).await {
                log::warn!("launcher: setting a timer again: {error}");
            }
        }
    }
}

async fn alive_units() -> Result<HashSet<String>, TimerError> {
    let pattern = format!("{}*.timer", timer_units::UNIT_PREFIX);
    let listed = Command::new("systemctl")
        .args(["--user", "list-units", "--all", "--plain", "--no-legend"])
        .arg(pattern)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await
        .map_err(|source| TimerError::Run {
            program: "systemctl",
            source,
        })?;
    let listed = String::from_utf8_lossy(&listed.stdout);
    Ok(listed
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(String::from)
        .collect())
}
