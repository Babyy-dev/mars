use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq)]
pub enum Down {
    Call { id: u64, op: String, args: Value },
    Tell { id: u64, body: Value },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Up {
    Note { id: u64, body: Value },
    Done { id: u64, body: Value },
    Failed { id: u64, code: String, msg: String },
}

#[derive(Serialize)]
struct Frame<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    args: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    done: Option<&'a Value>,
    id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    op: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tell: Option<&'a Value>,
}

impl Frame<'_> {
    fn new(id: u64) -> Self {
        Frame {
            args: None,
            done: None,
            id,
            note: None,
            op: None,
            tell: None,
        }
    }
}

impl Down {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Down::Call { id, op, args } => line(&Frame {
                args: Some(args),
                op: Some(op.as_str()),
                ..Frame::new(*id)
            }),
            Down::Tell { id, body } => line(&Frame {
                tell: Some(body),
                ..Frame::new(*id)
            }),
        }
    }

    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Down> {
        let mut message = serde_json::from_slice::<Value>(bytes).ok()?;
        let id = message.get("id").and_then(Value::as_u64)?;
        if let Some(body) = message.get_mut("tell") {
            return Some(Down::Tell {
                id,
                body: body.take(),
            });
        }
        Some(Down::Call {
            id,
            op: text(&message, "op"),
            args: message.get_mut("args").map_or(Value::Null, Value::take),
        })
    }
}

impl Up {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Up::Note { id, body } => line(&Frame {
                note: Some(body),
                ..Frame::new(*id)
            }),
            Up::Done { id, body } => line(&Frame {
                done: Some(body),
                ..Frame::new(*id)
            }),
            Up::Failed { id, code, msg } => {
                line(&json!({"id": id, "failed": {"code": code, "msg": msg}}))
            }
        }
    }

    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Up> {
        let mut message = serde_json::from_slice::<Value>(bytes).ok()?;
        let id = message.get("id").and_then(Value::as_u64)?;
        if let Some(body) = message.get_mut("note") {
            Some(Up::Note {
                id,
                body: body.take(),
            })
        } else if let Some(body) = message.get_mut("done") {
            Some(Up::Done {
                id,
                body: body.take(),
            })
        } else {
            message.get("failed").map(|failed| Up::Failed {
                id,
                code: text(failed, "code"),
                msg: text(failed, "msg"),
            })
        }
    }
}

fn line(message: &impl Serialize) -> Vec<u8> {
    let mut line = serde_json::to_vec(message).expect("a frame of JSON values always serializes");
    line.push(b'\n');
    line
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_and_up_keep_their_bytes_and_round_trip() {
        let call = Down::Call {
            id: 3,
            op: "a.b".into(),
            args: json!({"x": 1}),
        };
        assert_eq!(
            call.encode(),
            b"{\"args\":{\"x\":1},\"id\":3,\"op\":\"a.b\"}\n"
        );
        assert_eq!(Down::decode(&call.encode()), Some(call));
        let tell = Down::Tell {
            id: 3,
            body: json!("go"),
        };
        assert_eq!(tell.encode(), b"{\"id\":3,\"tell\":\"go\"}\n");
        assert_eq!(Down::decode(&tell.encode()), Some(tell));
        let failed = Up::Failed {
            id: 4,
            code: "failed".into(),
            msg: "no".into(),
        };
        assert_eq!(
            failed.encode(),
            b"{\"failed\":{\"code\":\"failed\",\"msg\":\"no\"},\"id\":4}\n"
        );
        assert_eq!(Up::decode(&failed.encode()), Some(failed));
        let note = Up::Note {
            id: 5,
            body: json!({"step": 1}),
        };
        assert_eq!(Up::decode(&note.encode()), Some(note));
        let done = Up::Done {
            id: 5,
            body: json!(null),
        };
        assert_eq!(Up::decode(&done.encode()), Some(done));
    }
}
