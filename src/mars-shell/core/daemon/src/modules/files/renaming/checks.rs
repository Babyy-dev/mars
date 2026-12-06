use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::super::naming::{self, NameProblem};
use super::super::trash::LONGEST_NAME_BYTES;
use super::batch::{Batch, EntryKind, FolderRules, Item};
use super::namer::Named;
use super::rule::Change;
use crate::util::windows_names;

const EMPTY: &str = "The new name is empty";
const SLASH: &str = "A name can't hold \"/\" or a null character";
const DOT: &str = "A name can't be \".\" or \"..\"";
const WINDOWS_NAME: &str = "This drive can't hold \" * : < > ? \\ | or control characters in a name, or a name that ends in a dot or space";
const BECOMES_HIDDEN: &str = "Starts with a dot, so it will be hidden";
const SPACE_AT_AN_END: &str = "Starts or ends with a space";
const WINDOWS_DEVICE: &str = "Windows keeps this name for a device, so it may not open there";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Row {
    pub new_name: OsString,
    pub changed: bool,
    pub bad: Option<String>,
    pub warns: Vec<String>,
    pub note: Option<String>,
}

#[must_use]
pub(super) fn checked(batch: &Batch, named: &[Named], change: Change) -> Vec<Row> {
    let items = &batch.items[..named.len()];
    let mut finals: HashMap<(&Path, OsString), usize> = HashMap::new();
    for (item, named) in items.iter().zip(named) {
        let key = batch.rules_of(item).key(&named.new_name).into_owned();
        *finals.entry((item.folder.as_path(), key)).or_default() += 1;
    }
    items
        .iter()
        .zip(named)
        .map(|(item, named)| {
            let rules = batch.rules_of(item);
            let changed = named.new_name != item.name;
            let mut warns = named.warns.clone();
            let bad = if changed {
                warns.extend(warnings(item, &named.new_name, rules, change));
                bad_reason(item, &named.new_name, rules, &finals)
            } else {
                None
            };
            Row {
                new_name: named.new_name.clone(),
                changed,
                bad,
                warns,
                note: named.note.clone(),
            }
        })
        .collect()
}

fn bad_reason(
    item: &Item,
    new_name: &OsStr,
    rules: &FolderRules,
    finals: &HashMap<(&Path, OsString), usize>,
) -> Option<String> {
    if let Some(problem) = naming::problem(new_name) {
        return Some(problem_text(problem, new_name));
    }
    let shown = new_name.to_string_lossy();
    if rules.windows_names && !windows_names::holds(&shown) {
        return Some(WINDOWS_NAME.to_owned());
    }
    let key = rules.key(new_name).into_owned();
    if rules.others.contains(&key) {
        return Some(format!("\"{shown}\" is already in this folder"));
    }
    let sharing = finals
        .get(&(item.folder.as_path(), key))
        .copied()
        .unwrap_or_default();
    (sharing > 1).then(|| format!("Another item would also be named \"{shown}\""))
}

fn problem_text(problem: NameProblem, new_name: &OsStr) -> String {
    match problem {
        NameProblem::Empty => EMPTY.to_owned(),
        NameProblem::Slash => SLASH.to_owned(),
        NameProblem::Dot => DOT.to_owned(),
        NameProblem::TooLong => format!(
            "Too long: {} bytes, the most is {LONGEST_NAME_BYTES}",
            new_name.len()
        ),
    }
}

fn warnings(item: &Item, new_name: &OsStr, rules: &FolderRules, change: Change) -> Vec<String> {
    let mut warns = Vec::new();
    let shown = new_name.to_string_lossy();
    if shown.starts_with('.') && !item.shown_name.starts_with('.') {
        warns.push(BECOMES_HIDDEN.to_owned());
    }
    if shown.starts_with(char::is_whitespace) || shown.ends_with(char::is_whitespace) {
        warns.push(SPACE_AT_AN_END.to_owned());
    }
    if rules.windows_names && windows_names::is_device_name(&shown) {
        warns.push(WINDOWS_DEVICE.to_owned());
    }
    if change == Change::Both && item.kind != EntryKind::Folder {
        warns.extend(extension_change(&item.name, new_name));
    }
    warns
}

fn extension_change(old_name: &OsStr, new_name: &OsStr) -> Option<String> {
    let was = naming::extension_bytes(old_name.as_bytes());
    let now = naming::extension_bytes(new_name.as_bytes());
    if was.eq_ignore_ascii_case(now) {
        return None;
    }
    let (was, now) = (String::from_utf8_lossy(was), String::from_utf8_lossy(now));
    Some(match (was.is_empty(), now.is_empty()) {
        (false, true) => format!("Extension .{was} is removed"),
        (true, _) => format!("Gets the extension .{now}"),
        (false, false) => format!("Extension changes from .{was} to .{now}"),
    })
}
