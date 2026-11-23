use std::path::PathBuf;

use rustix::fs::Stat;
use serde_json::Value;

use crate::args;
use crate::mailbox::CmdError;
use crate::util::tree_walk::is_folder;

const ALL_BITS: u32 = 0o777;
const SPECIAL_BITS: u32 = 0o7000;
const READ: u32 = 0o444;
const WRITE: u32 = 0o222;
const EXECUTE: u32 = 0o111;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Change {
    Whole(u32),
    Bits { add: u32, remove: u32 },
}

impl Change {
    #[must_use]
    fn applied_to(self, mode: u32) -> u32 {
        match self {
            Change::Whole(whole) => whole,
            Change::Bits { add, remove } => (mode & !remove | add) & ALL_BITS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Recursive {
    pub files_mode: u32,
    pub folders_mode: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub paths: Vec<PathBuf>,
    pub change: Option<Change>,
    pub group: Option<u32>,
    pub recursive: Option<Recursive>,
}

impl Request {
    pub(crate) fn parse(request: &Value) -> Result<Request, CmdError> {
        let parsed = Request {
            paths: paths(request)?,
            change: change(request)?,
            group: group(request)?,
            recursive: recursive(request)?,
        };
        if parsed.recursive.is_some() && parsed.change.is_some() {
            return Err(CmdError::bad_request(
                "recursive: replaces mode and set".to_string(),
            ));
        }
        if parsed.recursive.is_none() && parsed.change.is_none() && parsed.group.is_none() {
            return Err(CmdError::bad_request(
                "nothing to change: give mode, set, group or recursive".to_string(),
            ));
        }
        Ok(parsed)
    }

    #[must_use]
    pub(crate) fn wanted(&self, stat: &Stat) -> u32 {
        let current = stat.st_mode & ALL_BITS;
        let permissions = match (&self.recursive, &self.change) {
            (Some(modes), _) if is_folder(stat) => folder_mode(modes.folders_mode),
            (Some(modes), _) => modes.files_mode,
            (None, Some(change)) => change.applied_to(current),
            (None, None) => current,
        };
        stat.st_mode & SPECIAL_BITS | permissions
    }
}

pub(super) fn paths(request: &Value) -> Result<Vec<PathBuf>, CmdError> {
    let listed = request
        .get("paths")
        .and_then(Value::as_array)
        .filter(|listed| !listed.is_empty())
        .ok_or_else(|| CmdError::bad_request("paths: a list of paths".to_string()))?;
    listed
        .iter()
        .map(|path| {
            path.as_str()
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .ok_or_else(|| CmdError::bad_request("paths: absolute paths".to_string()))
        })
        .collect()
}

fn mode(text: &str) -> Result<u32, CmdError> {
    let digits_fit = (3..=4).contains(&text.len());
    let parsed = u32::from_str_radix(text, 8).ok().filter(|_| digits_fit);
    match parsed {
        Some(mode) if mode & SPECIAL_BITS != 0 => Err(CmdError::bad_request(
            "mode: setuid, setgid and sticky are not set or cleared here".to_string(),
        )),
        Some(mode) => Ok(mode),
        None => Err(CmdError::bad_request(
            "mode: three or four octal digits, like 0644".to_string(),
        )),
    }
}

fn change(request: &Value) -> Result<Option<Change>, CmdError> {
    let whole = args::optional_text(request, "mode")?;
    let set = request.get("set").filter(|set| !set.is_null());
    match (whole, set) {
        (Some(_), Some(_)) => Err(CmdError::bad_request("mode: not with set".to_string())),
        (Some(whole), None) => Ok(Some(Change::Whole(mode(whole)?))),
        (None, Some(set)) => bits(set).map(Some),
        (None, None) => Ok(None),
    }
}

fn bits(set: &Value) -> Result<Change, CmdError> {
    let who = match args::text(set, "who")? {
        "owner" => 0o700,
        "group" => 0o070,
        "other" => 0o007,
        "all" => ALL_BITS,
        _ => {
            return Err(CmdError::bad_request(
                "who: owner, group, other or all".to_string(),
            ));
        }
    };
    let (mut add, mut remove) = (0, 0);
    for (key, bit) in [("read", READ), ("write", WRITE), ("execute", EXECUTE)] {
        match set.get(key) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(true)) => add |= bit & who,
            Some(Value::Bool(false)) => remove |= bit & who,
            Some(_) => return Err(CmdError::bad_request(format!("{key}: a bool"))),
        }
    }
    Ok(Change::Bits { add, remove })
}

fn group(request: &Value) -> Result<Option<u32>, CmdError> {
    match request.get("group") {
        None | Some(Value::Null) => Ok(None),
        Some(gid) => gid
            .as_u64()
            .and_then(|gid| u32::try_from(gid).ok())
            .map(Some)
            .ok_or_else(|| CmdError::bad_request("group: a group id".to_string())),
    }
}

fn recursive(request: &Value) -> Result<Option<Recursive>, CmdError> {
    let Some(modes) = request.get("recursive").filter(|modes| !modes.is_null()) else {
        return Ok(None);
    };
    Ok(Some(Recursive {
        files_mode: mode(args::text(modes, "files_mode")?)?,
        folders_mode: mode(args::text(modes, "folders_mode")?)?,
    }))
}

#[must_use]
fn folder_mode(mode: u32) -> u32 {
    [0o700, 0o070, 0o007]
        .into_iter()
        .fold(mode, |kept, triple| {
            let read = triple & READ;
            if mode & read == 0 {
                kept & !(triple & EXECUTE)
            } else {
                kept
            }
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[expect(clippy::needless_pass_by_value, reason = "tests pass json! literals")]
    fn parse(request: Value) -> Result<Request, CmdError> {
        Request::parse(&request)
    }

    #[test]
    fn a_whole_mode_takes_three_or_four_octal_digits() {
        let parsed = parse(json!({"paths": ["/a"], "mode": "0640"})).unwrap();
        assert_eq!(parsed.change, Some(Change::Whole(0o640)));
        assert!(parse(json!({"paths": ["/a"], "mode": "640"})).is_ok());
        for bad in ["64", "06400", "0689", "rw-"] {
            assert!(
                parse(json!({"paths": ["/a"], "mode": bad})).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn special_bits_are_refused() {
        for special in ["4755", "2755", "1777"] {
            let refused = parse(json!({"paths": ["/a"], "mode": special})).unwrap_err();
            assert_eq!(refused.code, "bad_request", "{special}");
        }
    }

    #[test]
    fn set_changes_only_the_named_class_and_permission() {
        let parsed = parse(json!({
            "paths": ["/a"],
            "set": {"who": "group", "write": true, "read": false}
        }))
        .unwrap();
        let change = parsed.change.unwrap();
        assert_eq!(change.applied_to(0o644), 0o624);
        let everyone = parse(json!({"paths": ["/a"], "set": {"who": "all", "execute": true}}))
            .unwrap()
            .change
            .unwrap();
        assert_eq!(everyone.applied_to(0o644), 0o755);
    }

    #[test]
    fn recursive_replaces_mode_and_something_must_change() {
        let both = json!({
            "paths": ["/a"], "mode": "0644",
            "recursive": {"files_mode": "0644", "folders_mode": "0755"}
        });
        assert!(parse(both).is_err());
        assert!(parse(json!({"paths": ["/a"]})).is_err());
        assert!(parse(json!({"paths": ["a"], "mode": "0644"})).is_err());
        assert!(parse(json!({"paths": [], "mode": "0644"})).is_err());
    }

    #[test]
    fn folders_keep_execute_only_where_read_is_given() {
        assert_eq!(folder_mode(0o644), 0o644);
        assert_eq!(folder_mode(0o755), 0o755);
        assert_eq!(folder_mode(0o311), 0o200);
        assert_eq!(folder_mode(0o750), 0o750);
        assert_eq!(folder_mode(0o051), 0o050);
    }
}
