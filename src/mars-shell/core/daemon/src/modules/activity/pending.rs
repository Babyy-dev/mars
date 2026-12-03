use std::collections::HashMap;
use std::time::Duration;
use std::time::Instant;

use serde_json::Value;

use super::row::Row;
use super::switching::SwitchRequest;

const GIVE_UP_AFTER: Duration = Duration::from_secs(10);
const RESTART_SHOWN_FOR: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pending {
    Starting,
    Stopping,
    Quitting,
    Restarting,
}

impl Pending {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Pending::Starting => "starting",
            Pending::Stopping => "stopping",
            Pending::Quitting => "quitting",
            Pending::Restarting => "restarting",
        }
    }

    #[must_use]
    pub(super) fn of_command(verb: &str, args: &Value) -> Option<(String, Pending)> {
        let id = || args.get("id").and_then(Value::as_str).map(str::to_string);
        match verb {
            "activity.feature" => {
                let request = SwitchRequest::from_args(args).ok()?;
                let pending = if request.on {
                    Pending::Starting
                } else {
                    Pending::Stopping
                };
                Some((request.id, pending))
            }
            "activity.quit" | "activity.force_quit" => Some((id()?, Pending::Quitting)),
            "activity.restart" => Some((id()?, Pending::Restarting)),
            _ => None,
        }
    }

    fn settled(self, presence: Presence, waited: Duration) -> bool {
        if waited >= GIVE_UP_AFTER {
            return true;
        }
        let Presence { running, measured } = presence;
        match self {
            Pending::Starting => running || !measured,
            Pending::Stopping | Pending::Quitting => !running,
            Pending::Restarting => waited >= RESTART_SHOWN_FOR,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Presence {
    running: bool,
    measured: bool,
}

fn presence_of(rows: &[Row], id: &str) -> Presence {
    for row in rows {
        if row.id == id {
            return Presence {
                running: !row.pids.is_empty(),
                measured: row.counted_in.is_none(),
            };
        }
        if let Some(account) = row.accounts.iter().find(|account| account.id == id) {
            return Presence {
                running: !account.pids.is_empty(),
                measured: true,
            };
        }
    }
    Presence::default()
}

#[derive(Debug, Default)]
pub(super) struct InFlight {
    rows: HashMap<String, (Pending, Instant)>,
}

impl InFlight {
    pub(super) fn begin(&mut self, id: String, pending: Pending) {
        self.rows.insert(id, (pending, Instant::now()));
    }

    pub(super) fn end(&mut self, id: &str) {
        self.rows.remove(id);
    }

    pub(super) fn settle(&mut self, rows: &[Row]) {
        self.rows.retain(|id, (pending, since)| {
            !pending.settled(presence_of(rows, id), since.elapsed())
        });
    }

    #[must_use]
    pub(super) fn of(&self, id: &str) -> Option<Pending> {
        self.rows.get(id).map(|(pending, _)| *pending)
    }
}
