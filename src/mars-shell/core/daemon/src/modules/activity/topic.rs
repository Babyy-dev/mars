use std::collections::HashMap;

use serde_json::Value;
use serde_json::json;

use super::energy::RowEnergy;
use super::pending::InFlight;
use super::pending::Pending;
use super::row::Group;
use super::row::Row;
use super::row::State;
use super::sampler::ChildKind;
use super::sampler::ChildSample;
use super::sampler::RowSample;
use super::sampler::Usage;

pub(super) const TOPIC: &str = "activity";
const PERCENT: f64 = 100.0;
const NO_ENERGY: &str = "none";

pub(super) struct RowsShown<'shown> {
    pub rows: &'shown [Row],
    pub samples: &'shown [RowSample],
    pub energies: &'shown HashMap<String, RowEnergy>,
    pub in_flight: &'shown InFlight,
}

#[must_use]
pub(super) fn activity_json(summary: &Value, energy: &Value, shown: &RowsShown<'_>) -> Value {
    let groups: Vec<Value> = Group::ALL
        .iter()
        .map(|group| {
            let rows: Vec<Value> = shown
                .rows
                .iter()
                .zip(shown.samples)
                .filter(|(row, _)| row.kind.group() == *group)
                .map(|(row, sample)| {
                    row_json(row, sample, shown.energies.get(&row.id), shown.in_flight)
                })
                .collect();
            json!({"id": group.as_str(), "rows": rows})
        })
        .collect();
    json!({"summary": summary, "energy": energy, "groups": groups})
}

fn row_json(
    row: &Row,
    sample: &RowSample,
    energy: Option<&RowEnergy>,
    in_flight: &InFlight,
) -> Value {
    let Usage {
        cpu_share,
        memory_bytes,
        gpu_share,
        gpu_memory_bytes,
        ..
    } = sample.usage;
    let watts = energy.and_then(|energy| energy.watts);
    let children: Vec<Value> = sample
        .children
        .iter()
        .map(|child| child_json(child, row, &sample.usage, watts, in_flight))
        .collect();
    json!({
        "id": row.id,
        "kind": row.kind.as_str(),
        "name": row.name,
        "glyph": row.glyph,
        "icon": row.icon,
        "page": row.page,
        "detail": row.detail,
        "counted_in": row.counted_in,
        "cpu_percent": cpu_share * PERCENT,
        "memory_bytes": memory_bytes,
        "gpu_percent": gpu_share * PERCENT,
        "gpu_memory_bytes": gpu_memory_bytes,
        "energy_w": watts,
        "energy_level": energy.map_or(NO_ENERGY, |energy| energy.level),
        "energy_since_open_percent": energy.map_or(0.0, |energy| energy.since_open_percent),
        "state": row.state.as_str(),
        "pending": in_flight.of(&row.id).map(Pending::as_str),
        "switchable": row.switchable,
        "requires": row.requires,
        "actions": row.actions.iter().map(|action| action.as_str()).collect::<Vec<_>>(),
        "processes": Some(row.pids.len()).filter(|listed| *listed > 0),
        "children": children,
    })
}

fn share_of_watts(child: &Usage, row: &Usage, row_watts: Option<f64>) -> Option<f64> {
    let row_work = row.cpu_seconds + row.gpu_busy_seconds;
    let child_work = child.cpu_seconds + child.gpu_busy_seconds;
    row_watts.map(|watts| {
        if row_work > 0.0 {
            watts * (child_work / row_work).min(1.0)
        } else {
            0.0
        }
    })
}

fn child_json(
    child: &ChildSample,
    row: &Row,
    row_usage: &Usage,
    row_watts: Option<f64>,
    in_flight: &InFlight,
) -> Value {
    let account = row.accounts.iter().find(|account| account.id == child.id);
    let (kind, address, watts) = match &child.kind {
        ChildKind::Account => (
            "account",
            None,
            share_of_watts(&child.usage, row_usage, row_watts),
        ),
        ChildKind::Window { address } => ("window", Some(address.as_str()), None),
        ChildKind::Process => (
            "process",
            None,
            share_of_watts(&child.usage, row_usage, row_watts),
        ),
        ChildKind::Unit => (
            "unit",
            None,
            share_of_watts(&child.usage, row_usage, row_watts),
        ),
    };
    let mut shown = json!({
        "id": child.id,
        "kind": kind,
        "name": child.name,
        "cpu_percent": child.usage.cpu_share * PERCENT,
        "memory_bytes": child.usage.memory_bytes,
        "gpu_percent": child.usage.gpu_share * PERCENT,
        "gpu_memory_bytes": child.usage.gpu_memory_bytes,
        "energy_w": watts,
        "state": account.map_or(State::Always, |account| account.state).as_str(),
        "pending": in_flight.of(&child.id).map(Pending::as_str),
        "switchable": account.is_some() && row.switchable,
    });
    if let Some(address) = address {
        shown["address"] = json!(address);
    }
    shown
}
