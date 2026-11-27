use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
use serde_json::json;
use tokio::io::BufReader;
use tokio::process::Command;
use tokio::time::Instant;

use crate::hub::Hub;
use crate::util::desktop;
use crate::util::lines::read_line;
use crate::util::unit_name::app_identifier;
use crate::util::unit_name::plain_name;
use crate::util::unit_name::shorter_guesses;
use crate::util::unit_name::without_random_suffix;

const OOMD_KILLED: &str = "d989611b15e44c9dbf31e3c81256e4ed";
const UNIT_RESOURCES: &str = "ae8f7b866b0347b9af31fe1c80b127c0";
const UNIT_STARTED: &str = "39f53479d3a045ac8e11786248231fbf";
const HELD_FIELDS: [&str; 2] = ["MEMORY_PEAK", "MEMORY_SWAP_PEAK"];
const APP_PREFIX: &str = "app-";
const WORK_SCOPE: &str = "-work-";
const STARTED: &str = "Started ";
const STARTED_BY_SYSTEMD_RUN: &str = "[systemd-run] ";
const RESOURCES_WAIT: Duration = Duration::from_secs(5);
const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
const ICON: &str = "dialog-warning-symbolic";

#[derive(Debug, PartialEq, Eq)]
enum Victim {
    App { name: String, icon: Option<String> },
    AppTask { app: String, icon: Option<String> },
    Program(String),
}

pub(super) async fn watch(hub: Hub) {
    match follow(&hub).await {
        Ok(()) => log::warn!("activity: the journal stopped following memory kills"),
        Err(error) => log::warn!("activity: following the journal for memory kills: {error}"),
    }
}

async fn follow(hub: &Hub) -> io::Result<()> {
    let mut journal = Command::new("journalctl")
        .args(["--user", "--follow", "--lines=0", "--output=json"])
        .arg(format!("MESSAGE_ID={OOMD_KILLED}"))
        .arg(format!("MESSAGE_ID={UNIT_RESOURCES}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = journal
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("journalctl gave no output pipe"))?;
    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();
    let mut killed: HashMap<String, Instant> = HashMap::new();
    loop {
        let earliest = killed.values().min().copied();
        tokio::select! {
            more = read_line(&mut reader, &mut line) => {
                if !more? {
                    return Ok(());
                }
                if let Ok(entry) = serde_json::from_slice::<Value>(&line) {
                    take(hub, &entry, &mut killed).await;
                }
                line.clear();
            }
            () = until(earliest) => {
                let now = Instant::now();
                let late: Vec<String> = killed
                    .iter()
                    .filter(|(_, wait_until)| **wait_until <= now)
                    .map(|(unit, _)| unit.clone())
                    .collect();
                killed.retain(|_, wait_until| *wait_until > now);
                for unit in late {
                    tell(hub, &unit, None).await;
                }
            }
        }
    }
}

async fn until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

async fn take(hub: &Hub, entry: &Value, killed: &mut HashMap<String, Instant>) {
    let field = |name: &str| entry.get(name).and_then(Value::as_str);
    let Some(unit) = field("USER_UNIT") else {
        return;
    };
    match field("MESSAGE_ID") {
        Some(OOMD_KILLED) => {
            killed
                .entry(unit.to_string())
                .or_insert_with(|| Instant::now() + RESOURCES_WAIT);
        }
        Some(UNIT_RESOURCES) if killed.remove(unit).is_some() => {
            let held: u64 = HELD_FIELDS
                .iter()
                .filter_map(|name| field(name)?.parse::<u64>().ok())
                .sum();
            tell(hub, unit, Some(held).filter(|bytes| *bytes > 0)).await;
        }
        _ => {}
    }
}

async fn tell(hub: &Hub, unit: &str, held: Option<u64>) {
    let victim = match victim_app(unit) {
        Some(victim) => victim,
        None => Victim::Program(
            started_program(unit)
                .await
                .unwrap_or_else(|| plain_name(unit)),
        ),
    };
    let ran_out = match held {
        Some(bytes) => format!("It was using about {} when memory ran out.", size(bytes)),
        None => "Memory had run out.".to_string(),
    };
    let (summary, body, icon) = match victim {
        Victim::App { name, icon } => (format!("Closed {name} to free memory"), ran_out, icon),
        Victim::AppTask { app, icon } => (
            format!("Stopped a task in {app} to free memory"),
            format!("{ran_out} {app} itself is still open."),
            icon,
        ),
        Victim::Program(program) => (format!("Stopped {program} to free memory"), ran_out, None),
    };
    let post = json!({"app": "Activity", "summary": summary, "body": body,
                      "icon": icon.unwrap_or_else(|| ICON.to_string()),
                      "key": format!("memory-kill-{unit}")});
    if !hub.tell("notify", "notify.post", post) {
        log::warn!("activity: {unit} was closed to free memory, and notify isn't running");
    }
}

fn victim_app(unit: &str) -> Option<Victim> {
    if !unit.starts_with(APP_PREFIX) {
        return None;
    }
    let identifier = app_identifier(unit, &desktop::current_desktops())?;
    let apps = desktop::installed_apps();
    let app = shorter_guesses(&identifier)
        .into_iter()
        .find_map(|guess| apps.app_for(guess));
    let (name, icon) = match app {
        Some(app) => (app.name, app.icon),
        None => (without_random_suffix(&identifier).to_string(), None),
    };
    Some(if unit.contains(WORK_SCOPE) {
        Victim::AppTask { app: name, icon }
    } else {
        Victim::App { name, icon }
    })
}

async fn started_program(unit: &str) -> Option<String> {
    let output = Command::new("journalctl")
        .args(["--user", "--lines=1", "--output=json"])
        .arg(format!("USER_UNIT={unit}"))
        .arg(format!("MESSAGE_ID={UNIT_STARTED}"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    let entry: Value = serde_json::from_slice(output.stdout.trim_ascii()).ok()?;
    program_of_start(entry.get("MESSAGE")?.as_str()?)
}

fn program_of_start(message: &str) -> Option<String> {
    let command = message
        .strip_prefix(STARTED)?
        .strip_prefix(STARTED_BY_SYSTEMD_RUN)?;
    let program = command.split_whitespace().next()?;
    Some(Path::new(program).file_name()?.to_str()?.to_string())
}

fn size(bytes: u64) -> String {
    if bytes >= GIB {
        format!("{:.1} GB", bytes as f64 / GIB as f64)
    } else {
        format!("{} MB", bytes / MIB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_started_by_the_shims_is_named_by_its_program() {
        assert_eq!(
            program_of_start(
                "Started [systemd-run] /home/someone/.cargo/bin/cargo test -p mars-core --profile quick."
            ),
            Some("cargo".to_string())
        );
        assert_eq!(program_of_start("Started Some Service."), None);
    }

    #[test]
    fn sizes_read_in_gigabytes_from_one_gigabyte() {
        assert_eq!(size(4_671_430_656 + 2_481_631_232), "6.7 GB");
        assert_eq!(size(300 * MIB), "300 MB");
    }

    #[test]
    fn a_unit_outside_the_app_scopes_is_no_app() {
        assert_eq!(victim_app("run-p192787-i190382.scope"), None);
    }
}
