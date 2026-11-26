use std::borrow::Cow;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    State,
    List,
    Stream,
    Events,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Ui,
    Locker,
    Ctl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownRole;

impl FromStr for Role {
    type Err = UnknownRole;

    fn from_str(name: &str) -> Result<Role, UnknownRole> {
        match name {
            "ui" => Ok(Role::Ui),
            "locker" => Ok(Role::Locker),
            "ctl" => Ok(Role::Ctl),
            _ => Err(UnknownRole),
        }
    }
}

impl Role {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Ui => "ui",
            Role::Locker => "locker",
            Role::Ctl => "ctl",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TopicInfo {
    pub name: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum ToCore {
    Hello {
        proto: u32,
        role: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        build: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pid: Option<u32>,
    },
    Sub {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        topics: Vec<String>,
    },
    Unsub {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        topics: Vec<String>,
    },
    Resync {
        topic: String,
    },
    Cmd {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(rename = "do")]
        verb: String,
        #[serde(default = "empty_object")]
        args: Value,
    },
    Bye {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum FromCore<'a> {
    Welcome {
        proto: u32,
        build: Cow<'a, str>,
        session: Cow<'a, str>,
        profile: Cow<'a, str>,
        topics: Vec<TopicInfo>,
    },
    Bye {
        why: Cow<'a, str>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proto: Option<u32>,
    },
    Snap {
        topic: Cow<'a, str>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seq: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ready: Option<bool>,
        data: Cow<'a, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        more: Option<bool>,
    },
    Rows {
        topic: Cow<'a, str>,
        seq: u64,
        data: Cow<'a, [Value]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        more: Option<bool>,
    },
    Set {
        topic: Cow<'a, str>,
        seq: u64,
        data: Cow<'a, Value>,
    },
    List {
        topic: Cow<'a, str>,
        seq: u64,
        ops: Cow<'a, [ListOp]>,
    },
    Val {
        topic: Cow<'a, str>,
        data: Cow<'a, Value>,
    },
    Ev {
        channel: Cow<'a, str>,
        ev: Cow<'a, str>,
        #[serde(default)]
        data: Cow<'a, Value>,
    },
    Ok {
        id: Cow<'a, str>,
        #[serde(default = "empty_object_cow")]
        data: Cow<'a, Value>,
    },
    Err {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<Cow<'a, str>>,
        code: Cow<'a, str>,
        #[serde(default)]
        msg: Cow<'a, str>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<Cow<'a, Value>>,
    },
}

pub type Msg = FromCore<'static>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum ListOp {
    Insert { at: usize, rows: Vec<Value> },
    Remove { at: usize, n: usize },
    Update { at: usize, id: String, set: Value },
    Move { from: usize, to: usize },
    Reset { rows: Vec<Value> },
}

fn empty_object() -> Value {
    Value::Object(Map::default())
}

fn empty_object_cow() -> Cow<'static, Value> {
    Cow::Owned(empty_object())
}

impl FromCore<'_> {
    #[must_use]
    pub fn to_line(&self) -> Vec<u8> {
        line_of(self)
    }
}

impl ToCore {
    #[must_use]
    pub fn to_line(&self) -> Vec<u8> {
        line_of(self)
    }
}

fn line_of(msg: &impl Serialize) -> Vec<u8> {
    let mut line = serde_json::to_vec(msg).expect("a message always serializes");
    line.push(b'\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hello_and_cmd_parse_from_hand_typed_lines() {
        let m: ToCore = serde_json::from_str(r#"{"t":"hello","proto":1,"role":"ctl"}"#).unwrap();
        assert_eq!(
            m,
            ToCore::Hello {
                proto: 1,
                role: "ctl".into(),
                build: None,
                pid: None
            }
        );
        let m: ToCore = serde_json::from_str(r#"{"t":"cmd","id":"1","do":"core.ping"}"#).unwrap();
        assert_eq!(
            m,
            ToCore::Cmd {
                id: Some("1".into()),
                verb: "core.ping".into(),
                args: json!({})
            }
        );
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let m: Msg = serde_json::from_str(r#"{"t":"ok","id":"7","data":{},"later":true}"#).unwrap();
        assert!(matches!(m, FromCore::Ok { .. }));
    }

    #[test]
    fn list_ops_have_the_documented_shape() {
        let op = ListOp::Remove { at: 50, n: 1 };
        assert_eq!(
            serde_json::to_value(&op).unwrap(),
            json!({"op":"remove","at":50,"n":1})
        );
        let msg = FromCore::List {
            topic: "x".into(),
            seq: 3,
            ops: Cow::Owned(vec![op]),
        };
        let text = String::from_utf8(msg.to_line()).unwrap();
        assert_eq!(
            text,
            "{\"t\":\"list\",\"topic\":\"x\",\"seq\":3,\"ops\":[{\"op\":\"remove\",\"at\":50,\"n\":1}]}\n"
        );
    }
}
