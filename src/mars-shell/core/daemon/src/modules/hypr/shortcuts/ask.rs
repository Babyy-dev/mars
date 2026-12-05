use serde_json::Value;

use super::Chord;
use super::limits;
use super::store::{Run, is_app_id};
use crate::mailbox::CmdError;
use crate::modules::hypr::key_combo::{Modifier, Modifiers};

const BINDINGS: &str = "hypr.bindings";
const NAME: &str = "hypr.shortcut_name";
const SET: &str = "hypr.shortcut_set";
const ADD: &str = "hypr.shortcut_add";
const REMOVE: &str = "hypr.shortcut_remove";
const RESET: &str = "hypr.shortcut_reset";
pub(crate) const VERBS: [&str; 6] = [BINDINGS, NAME, SET, ADD, REMOVE, RESET];

const ID: &str = "id";
const KEYS: &str = "keys";
const MODIFIERS: &str = "modifiers";
const KEYCODE: &str = "keycode";
const SHORTCUT_NAME: &str = "name";
const APP: &str = "app";
const COMMAND: &str = "command";
const ALL: &str = "all";

pub(super) enum Ask {
    Bindings,
    Name { id: Option<String>, chord: Chord },
    Edit(Edit),
}

pub(super) enum Edit {
    Set { id: String, change: Change },
    Add { id: Option<String>, wanted: Wanted },
    Remove { id: String },
    Reset(Reset),
}

pub(super) enum Change {
    Keys(Vec<String>),
    Modifiers(Modifiers),
}

pub(super) struct Wanted {
    pub(super) name: String,
    pub(super) run: Run,
    pub(super) keys: Vec<String>,
}

pub(super) enum Reset {
    One(String),
    All,
}

impl Ask {
    pub(super) fn of(verb: &str, args: &Value) -> Result<Ask, CmdError> {
        match verb {
            BINDINGS => Ok(Ask::Bindings),
            NAME => Ok(Ask::Name {
                id: text(args, ID).map(str::to_string),
                chord: chord_of(args)?,
            }),
            SET => Ok(Ask::Edit(Edit::Set {
                id: id_of(args)?,
                change: change_of(args)?,
            })),
            ADD => Ok(Ask::Edit(Edit::Add {
                id: text(args, ID).map(str::to_string),
                wanted: wanted_of(args)?,
            })),
            REMOVE => Ok(Ask::Edit(Edit::Remove { id: id_of(args)? })),
            RESET => Ok(Ask::Edit(Edit::Reset(reset_of(args)?))),
            _ => Err(CmdError::unknown(format!("no command {verb}"))),
        }
    }
}

fn text<'a>(args: &'a Value, field: &str) -> Option<&'a str> {
    args.get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn id_of(args: &Value) -> Result<String, CmdError> {
    text(args, ID)
        .map(str::to_string)
        .ok_or_else(|| CmdError::bad_request("id: a shortcut's id".into()))
}

fn modifiers_of(config: &str) -> Result<Modifiers, CmdError> {
    config
        .parse()
        .map_err(|error| CmdError::bad_request(format!("modifiers: {error}")))
}

fn chord_of(args: &Value) -> Result<Chord, CmdError> {
    let usage = || CmdError::bad_request("modifiers: a list of SUPER, CTRL, ALT and SHIFT".into());
    let held: Vec<Modifier> = args
        .get(MODIFIERS)
        .and_then(Value::as_array)
        .ok_or_else(usage)?
        .iter()
        .map(|modifier| modifier.as_str()?.parse().ok())
        .collect::<Option<_>>()
        .ok_or_else(usage)?;
    let keycode = args
        .get(KEYCODE)
        .and_then(Value::as_u64)
        .and_then(|keycode| u32::try_from(keycode).ok())
        .ok_or_else(|| CmdError::bad_request("keycode: the key's xkb keycode".into()))?;
    Ok(Chord {
        modifiers: Modifiers::of(&held),
        keycode,
    })
}

fn keys_of(args: &Value) -> Result<Vec<String>, CmdError> {
    let usage = || {
        CmdError::bad_request(format!(
            "keys: a list of at most {} keys, like \"SUPER+q\"",
            limits::MOST_KEYS
        ))
    };
    let keys: Vec<String> = args
        .get(KEYS)
        .and_then(Value::as_array)
        .ok_or_else(usage)?
        .iter()
        .map(|combo| combo.as_str().map(str::to_string))
        .collect::<Option<_>>()
        .ok_or_else(usage)?;
    if !limits::are_combos(&keys) {
        return Err(usage());
    }
    Ok(keys)
}

fn change_of(args: &Value) -> Result<Change, CmdError> {
    match (args.get(KEYS), args.get(MODIFIERS).and_then(Value::as_str)) {
        (Some(_), None) => Ok(Change::Keys(keys_of(args)?)),
        (None, Some(held)) => {
            let modifiers = modifiers_of(held)?;
            if modifiers.is_empty() {
                return Err(CmdError::bad_request(
                    "modifiers: hold at least one of SUPER, CTRL, ALT and SHIFT".into(),
                ));
            }
            Ok(Change::Modifiers(modifiers))
        }
        _ => Err(CmdError::bad_request(
            "keys (a list) or modifiers (\"SUPER+ALT\"), one of them".into(),
        )),
    }
}

fn run_of(args: &Value) -> Result<Run, CmdError> {
    let run = match (text(args, APP), text(args, COMMAND)) {
        (Some(app), None) if is_app_id(app) => Run::App(app.to_string()),
        (Some(app), None) => {
            return Err(CmdError::bad_request(format!(
                "{app} isn't an app's id: letters, digits, dots, dashes and underscores."
            )));
        }
        (None, Some(command)) => Run::Command(command.to_string()),
        _ => {
            return Err(CmdError::bad_request(
                "app or command: a shortcut opens an app or runs a command, one of them".into(),
            ));
        }
    };
    if !limits::is_run(&run.line()) {
        return Err(CmdError::bad_request(format!(
            "app or command: at most {} bytes",
            limits::LONGEST_RUN_BYTES
        )));
    }
    Ok(run)
}

fn wanted_of(args: &Value) -> Result<Wanted, CmdError> {
    let name = text(args, SHORTCUT_NAME)
        .ok_or_else(|| CmdError::bad_request("A shortcut needs a name.".into()))?;
    if !limits::is_name(name) {
        return Err(CmdError::bad_request(format!(
            "name: at most {} bytes",
            limits::LONGEST_NAME_BYTES
        )));
    }
    Ok(Wanted {
        name: name.to_string(),
        run: run_of(args)?,
        keys: keys_of(args)?,
    })
}

fn reset_of(args: &Value) -> Result<Reset, CmdError> {
    let all = args.get(ALL).and_then(Value::as_bool).unwrap_or_default();
    match (text(args, ID), all) {
        (Some(id), false) => Ok(Reset::One(id.to_string())),
        (None, true) => Ok(Reset::All),
        _ => Err(CmdError::bad_request(
            "id (one shortcut) or all: true, one of them".into(),
        )),
    }
}
