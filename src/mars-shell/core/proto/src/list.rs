use std::collections::HashMap;
use std::collections::HashSet;

use serde_json::Value;
use thiserror::Error;

use crate::msg::ListOp;
use crate::patch;

#[must_use]
pub fn id_of(row: &Value) -> Option<&str> {
    row.get("list_id")
        .or_else(|| row.get("id"))
        .and_then(Value::as_str)
}

#[must_use]
pub fn diff(old: &[Value], new: &[Value]) -> Vec<ListOp> {
    if old == new {
        return Vec::new();
    }
    let (Some(old_ids), Some(new_ids)) = (unique_ids(old), unique_ids(new)) else {
        return reset_to(new);
    };
    let new_index = index_by_id(&new_ids);
    let old_index = index_by_id(&old_ids);
    let mut ops = removals(&old_ids, &new_index);
    let kept: Vec<&str> = old_ids
        .iter()
        .copied()
        .filter(|id| new_index.contains_key(id))
        .collect();
    if kept.is_empty() && !old.is_empty() && !new.is_empty() {
        return reset_to(new);
    }
    ops.extend(moves_and_inserts(kept, new, &new_ids, &old_index));
    ops.extend(updates(old, new, &new_ids, &old_index));
    if !new.is_empty() && ops.len() > new.len() {
        return reset_to(new);
    }
    ops
}

fn reset_to(new: &[Value]) -> Vec<ListOp> {
    vec![ListOp::Reset { rows: new.to_vec() }]
}

fn index_by_id<'row>(ids: &[&'row str]) -> HashMap<&'row str, usize> {
    ids.iter()
        .enumerate()
        .map(|(index, id)| (*id, index))
        .collect()
}

fn removals(old_ids: &[&str], new_index: &HashMap<&str, usize>) -> Vec<ListOp> {
    let mut ops = Vec::new();
    let mut index = old_ids.len();
    while index > 0 {
        index -= 1;
        if new_index.contains_key(old_ids[index]) {
            continue;
        }
        let last_removed = index;
        while index > 0 && !new_index.contains_key(old_ids[index - 1]) {
            index -= 1;
        }
        ops.push(ListOp::Remove {
            at: index,
            n: last_removed - index + 1,
        });
    }
    ops
}

fn moves_and_inserts<'row>(
    mut current: Vec<&'row str>,
    new: &[Value],
    new_ids: &[&'row str],
    old_index: &HashMap<&str, usize>,
) -> Vec<ListOp> {
    let stable = rows_that_stay(&current, new_ids);
    let mut ops = Vec::new();
    let mut index = new_ids.len();
    while index > 0 {
        index -= 1;
        let id = new_ids[index];
        if stable.contains(id) {
            continue;
        }
        if old_index.contains_key(id) {
            let from = position(&current, id);
            current.remove(from);
            let to = anchor_position(&current, new_ids, index);
            current.insert(to, id);
            ops.push(ListOp::Move { from, to });
            continue;
        }
        let last_inserted = index;
        while index > 0 && !old_index.contains_key(new_ids[index - 1]) {
            index -= 1;
        }
        let at = anchor_position(&current, new_ids, last_inserted);
        current.splice(at..at, new_ids[index..=last_inserted].iter().copied());
        ops.push(ListOp::Insert {
            at,
            rows: new[index..=last_inserted].to_vec(),
        });
    }
    ops
}

fn rows_that_stay<'row>(current: &[&'row str], new_ids: &[&str]) -> HashSet<&'row str> {
    let new_index = index_by_id(new_ids);
    let new_positions: Vec<usize> = current.iter().map(|id| new_index[id]).collect();
    current
        .iter()
        .zip(longest_increasing_members(&new_positions))
        .filter(|(_, on_longest_run)| *on_longest_run)
        .map(|(id, _)| *id)
        .collect()
}

fn anchor_position(current: &[&str], new_ids: &[&str], placed: usize) -> usize {
    match new_ids.get(placed + 1) {
        Some(successor) => position(current, successor),
        None => current.len(),
    }
}

fn updates(
    old: &[Value],
    new: &[Value],
    new_ids: &[&str],
    old_index: &HashMap<&str, usize>,
) -> Vec<ListOp> {
    let mut ops = Vec::new();
    for (at, row) in new.iter().enumerate() {
        let id = new_ids[at];
        let Some(&was) = old_index.get(id) else {
            continue;
        };
        if let Some(set) = patch::diff(&old[was], row) {
            ops.push(ListOp::Update {
                at,
                id: id.to_string(),
                set,
            });
        }
    }
    ops
}

#[derive(Debug, Error)]
pub enum ListError {
    #[error("insert at {at} past the end ({len})")]
    InsertPastEnd { at: usize, len: usize },
    #[error("remove {n} at {at} past the end ({len})")]
    RemovePastEnd { n: usize, at: usize, len: usize },
    #[error("update at {at} past the end")]
    UpdatePastEnd { at: usize },
    #[error("update at {at}: id {id} isn't the row there")]
    UpdateWrongRow { at: usize, id: String },
    #[error("move {from} -> {to} out of range ({len})")]
    MoveOutOfRange { from: usize, to: usize, len: usize },
}

pub fn apply(list: &mut Vec<Value>, ops: &[ListOp]) -> Result<(), ListError> {
    for op in ops {
        match op {
            ListOp::Insert { at, rows } => {
                if *at > list.len() {
                    return Err(ListError::InsertPastEnd {
                        at: *at,
                        len: list.len(),
                    });
                }
                list.splice(*at..*at, rows.iter().cloned());
            }
            ListOp::Remove { at, n } => {
                if at + n > list.len() {
                    return Err(ListError::RemovePastEnd {
                        n: *n,
                        at: *at,
                        len: list.len(),
                    });
                }
                list.drain(*at..at + n);
            }
            ListOp::Update { at, id, set } => {
                let row = list
                    .get_mut(*at)
                    .ok_or(ListError::UpdatePastEnd { at: *at })?;
                if id_of(row) != Some(id.as_str()) {
                    return Err(ListError::UpdateWrongRow {
                        at: *at,
                        id: id.clone(),
                    });
                }
                patch::apply(row, set);
            }
            ListOp::Move { from, to } => {
                if *from >= list.len() || *to >= list.len() {
                    return Err(ListError::MoveOutOfRange {
                        from: *from,
                        to: *to,
                        len: list.len(),
                    });
                }
                let row = list.remove(*from);
                list.insert(*to, row);
            }
            ListOp::Reset { rows } => list.clone_from(rows),
        }
    }
    Ok(())
}

fn unique_ids(rows: &[Value]) -> Option<Vec<&str>> {
    let ids: Option<Vec<&str>> = rows.iter().map(id_of).collect();
    let ids = ids?;
    let mut seen = HashSet::with_capacity(ids.len());
    ids.iter().all(|id| seen.insert(*id)).then_some(ids)
}

fn position(current: &[&str], id: &str) -> usize {
    current
        .iter()
        .position(|row_id| *row_id == id)
        .expect("the anchor is in the list")
}

fn longest_increasing_members(values: &[usize]) -> Vec<bool> {
    let mut smallest_tail_by_length: Vec<usize> = Vec::new();
    let mut predecessor: Vec<Option<usize>> = vec![None; values.len()];
    for (index, &value) in values.iter().enumerate() {
        let length = smallest_tail_by_length.partition_point(|&tail| values[tail] < value);
        if length > 0 {
            predecessor[index] = Some(smallest_tail_by_length[length - 1]);
        }
        if length == smallest_tail_by_length.len() {
            smallest_tail_by_length.push(index);
        } else {
            smallest_tail_by_length[length] = index;
        }
    }
    let mut members = vec![false; values.len()];
    let mut member = smallest_tail_by_length.last().copied();
    while let Some(index) = member {
        members[index] = true;
        member = predecessor[index];
    }
    members
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rows(ids: &[&str]) -> Vec<Value> {
        ids.iter().map(|id| json!({"id": id, "v": 0})).collect()
    }

    fn check(old: &[Value], new: &[Value]) -> Vec<ListOp> {
        let ops = diff(old, new);
        let mut copy = old.to_vec();
        apply(&mut copy, &ops).unwrap_or_else(|e| panic!("{e}: {ops:?}"));
        assert_eq!(copy, new, "ops {ops:?}");
        ops
    }

    #[test]
    fn one_row_to_the_bottom_is_one_move() {
        let ops = check(
            &rows(&["a", "b", "c", "d", "e"]),
            &rows(&["b", "c", "d", "e", "a"]),
        );
        assert_eq!(ops, vec![ListOp::Move { from: 0, to: 4 }]);
    }

    #[test]
    fn a_new_row_on_top_is_one_insert() {
        let ops = check(&rows(&["a", "b"]), &rows(&["n", "a", "b"]));
        assert_eq!(
            ops,
            vec![ListOp::Insert {
                at: 0,
                rows: rows(&["n"])
            }]
        );
    }

    #[test]
    fn a_changed_row_is_an_update_with_a_patch() {
        let old = rows(&["a", "b"]);
        let mut new = old.clone();
        new[1]["v"] = json!(5);
        let ops = check(&old, &new);
        assert_eq!(
            ops,
            vec![ListOp::Update {
                at: 1,
                id: "b".into(),
                set: json!({"v":5})
            }]
        );
    }

    #[test]
    fn a_row_keeps_its_place_by_list_id_while_its_id_changes() {
        let old = vec![json!({"id": "a"}), json!({"id": "sending-1"})];
        let new = vec![
            json!({"id": "a"}),
            json!({"id": "m9", "list_id": "sending-1"}),
        ];
        let ops = check(&old, &new);
        assert_eq!(
            ops,
            vec![ListOp::Update {
                at: 1,
                id: "sending-1".into(),
                set: json!({"id": "m9", "list_id": "sending-1"})
            }]
        );
    }

    #[test]
    fn runs_of_removals_merge() {
        let ops = check(&rows(&["a", "b", "c", "d", "e"]), &rows(&["a", "e"]));
        assert_eq!(ops, vec![ListOp::Remove { at: 1, n: 3 }]);
    }

    #[test]
    fn emptying_the_list_is_a_remove() {
        let ops = check(&rows(&["a", "b"]), &[]);
        assert_eq!(ops, vec![ListOp::Remove { at: 0, n: 2 }]);
    }

    #[test]
    fn duplicate_ids_fall_back_to_reset() {
        let ops = check(&rows(&["a"]), &rows(&["b", "b"]));
        assert!(matches!(ops.as_slice(), [ListOp::Reset { .. }]));
    }

    #[test]
    fn fuzzed_edits_always_reproduce_the_new_list() {
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut rnd = move |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let bound = u64::try_from(bound.max(1)).unwrap();
            usize::try_from(state % bound).unwrap()
        };
        let mut next_id = 0_u64;
        let mut list: Vec<Value> = Vec::new();
        for _ in 0..20_000 {
            let mut new = list.clone();
            for _ in 0..=rnd(6) {
                match rnd(5) {
                    0 => {
                        next_id += 1;
                        let at = rnd(new.len() + 1);
                        new.insert(at, json!({"id": next_id.to_string(), "v": rnd(3)}));
                    }
                    1 if !new.is_empty() => {
                        new.remove(rnd(new.len()));
                    }
                    2 if !new.is_empty() => {
                        let at = rnd(new.len());
                        new[at]["v"] = json!(rnd(3));
                        if rnd(4) == 0 {
                            new[at]["extra"] = json!({"x": rnd(2)});
                        }
                    }
                    3 if new.len() > 1 => {
                        let row = new.remove(rnd(new.len()));
                        new.insert(rnd(new.len() + 1), row);
                    }
                    _ if new.len() > 12 => new.truncate(rnd(12)),
                    _ => {}
                }
            }
            check(&list, &new);
            list = new;
        }
    }
}
