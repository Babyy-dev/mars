use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Value, json};

use super::helper::encoded;

#[derive(Clone)]
pub(crate) struct Writer {
    id: u64,
    out: Arc<Mutex<io::Stdout>>,
}

impl Writer {
    pub(crate) fn note(&self, body: Value) {
        let mut message = json!({"id": self.id});
        message["note"] = body;
        self.write(&message);
    }

    fn write(&self, message: &Value) {
        let line = encoded(message);
        let mut out = self
            .out
            .lock()
            .expect("no code panics under the helper's output lock");
        if out.write_all(&line).and_then(|()| out.flush()).is_err() {
            std::process::exit(0);
        }
    }
}

type Tells = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

pub(crate) struct Request {
    pub op: String,
    pub args: Value,
    writer: Writer,
    told: Option<Receiver<Value>>,
    tells: Tells,
    answered: bool,
}

impl Request {
    pub(crate) fn note(&self, body: Value) {
        self.writer.note(body);
    }

    pub(crate) fn done(mut self, body: Value) {
        self.answered = true;
        let mut message = json!({"id": self.writer.id});
        message["done"] = body;
        self.writer.write(&message);
    }

    pub(crate) fn fail(mut self, code: &str, msg: &str) {
        self.answered = true;
        self.writer
            .write(&json!({"id": self.writer.id, "failed": {"code": code, "msg": msg}}));
    }

    #[must_use]
    pub(crate) fn take_told(&mut self) -> Option<Receiver<Value>> {
        self.told.take()
    }

    #[must_use]
    pub(crate) fn writer(&self) -> Writer {
        self.writer.clone()
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        tells_of(&self.tells).remove(&self.writer.id);
        if !self.answered {
            self.writer.write(&json!({
                "id": self.writer.id,
                "failed": {"code": "failed", "msg": "the helper gave no answer"},
            }));
        }
    }
}

pub(crate) fn serve(dispatch: fn(Request)) -> ! {
    let out = Arc::new(Mutex::new(io::stdout()));
    let tells: Tells = Arc::default();
    for line in io::stdin().lock().split(b'\n') {
        let Ok(line) = line else {
            break;
        };
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        let Some(id) = message.get("id").and_then(Value::as_u64) else {
            continue;
        };
        if let Some(body) = message.get("tell") {
            if let Some(tell) = tells_of(&tells).get(&id) {
                tell.send(body.clone()).ok();
            }
            continue;
        }
        let (tell, told) = mpsc::channel();
        tells_of(&tells).insert(id, tell);
        let request = Request {
            op: message
                .get("op")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            args: message.get("args").cloned().unwrap_or(Value::Null),
            writer: Writer {
                id,
                out: Arc::clone(&out),
            },
            told: Some(told),
            tells: Arc::clone(&tells),
            answered: false,
        };
        let _unstarted_answers_failed_when_dropped = thread::Builder::new()
            .name(format!("helper-{id}"))
            .spawn(move || dispatch(request));
    }
    std::process::exit(0)
}

fn tells_of(tells: &Tells) -> std::sync::MutexGuard<'_, HashMap<u64, Sender<Value>>> {
    tells
        .lock()
        .expect("no code panics under the helper's tells lock")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::helper::TEST_CHILD;

    #[test]
    fn child() {
        if std::env::var_os(TEST_CHILD).is_some() {
            super::serve(crate::modules::helper_ops::run);
        }
    }
}
