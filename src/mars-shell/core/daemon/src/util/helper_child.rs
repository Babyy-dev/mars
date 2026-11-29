use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use mars_core_proto::child::{Down, Up};
use serde_json::Value;

#[derive(Clone)]
pub(crate) struct Writer {
    id: u64,
    out: Arc<Mutex<io::Stdout>>,
}

impl Writer {
    pub(crate) fn note(&self, body: Value) {
        self.write(&Up::Note { id: self.id, body });
    }

    fn write(&self, message: &Up) {
        let line = message.encode();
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
        self.writer.write(&Up::Done {
            id: self.writer.id,
            body,
        });
    }

    pub(crate) fn fail(mut self, code: &str, msg: &str) {
        self.answered = true;
        self.writer.write(&Up::Failed {
            id: self.writer.id,
            code: code.to_string(),
            msg: msg.to_string(),
        });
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
            self.writer.write(&Up::Failed {
                id: self.writer.id,
                code: "failed".to_string(),
                msg: "the helper gave no answer".to_string(),
            });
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
        let Some(message) = Down::decode(&line) else {
            continue;
        };
        let (id, op, args) = match message {
            Down::Tell { id, body } => {
                if let Some(tell) = tells_of(&tells).get(&id) {
                    tell.send(body).ok();
                }
                continue;
            }
            Down::Call { id, op, args } => (id, op, args),
        };
        let (tell, told) = mpsc::channel();
        tells_of(&tells).insert(id, tell);
        let request = Request {
            op,
            args,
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
