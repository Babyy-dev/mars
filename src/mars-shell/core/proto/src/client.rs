use std::borrow::Cow;
use std::collections::VecDeque;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::io::{self, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::PROTO;
use crate::line;
use crate::msg::{FromCore, Msg, Role, ToCore, TopicInfo};

const READ_BUFFER_BYTES: usize = 64 * 1024;
const SHORTEST_READ_TIMEOUT: Duration = Duration::from_millis(1);

#[derive(Clone, Debug)]
pub struct Welcome {
    pub build: String,
    pub session: String,
    pub profile: String,
    pub topics: Vec<TopicInfo>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CallError {
    pub code: String,
    pub msg: String,
    pub detail: Option<Value>,
}

impl Display for CallError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.msg.is_empty() {
            write!(f, "{}", self.code)
        } else {
            write!(f, "{}: {}", self.code, self.msg)
        }
    }
}

impl Error for CallError {}

pub struct Client {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    pub welcome: Welcome,
    backlog: VecDeque<Msg>,
    next_id: u64,
    line_buffer: Vec<u8>,
}

impl Client {
    pub fn connect(path: &Path, role: Role) -> io::Result<Client> {
        let stream = UnixStream::connect(path)?;
        let writer = stream.try_clone()?;
        let mut client = Client {
            reader: BufReader::with_capacity(READ_BUFFER_BYTES, stream),
            writer,
            welcome: Welcome {
                build: String::new(),
                session: String::new(),
                profile: String::new(),
                topics: vec![],
            },
            backlog: VecDeque::new(),
            next_id: 0,
            line_buffer: Vec::new(),
        };
        client.send(&ToCore::Hello {
            proto: PROTO,
            role: role.as_str().into(),
            build: Some(env!("CARGO_PKG_VERSION").into()),
            pid: Some(std::process::id()),
        })?;
        match client.read()? {
            FromCore::Welcome {
                build,
                session,
                profile,
                topics,
                ..
            } => {
                client.welcome = Welcome {
                    build: build.into(),
                    session: session.into(),
                    profile: profile.into(),
                    topics,
                };
                Ok(client)
            }
            FromCore::Bye { why, .. } => Err(io::Error::new(
                io::ErrorKind::ConnectionRefused,
                format!("bye: {why}"),
            )),
            other => Err(invalid(format!("expected welcome, got {other:?}"))),
        }
    }

    pub fn send(&mut self, msg: &ToCore) -> io::Result<()> {
        self.writer.write_all(&msg.to_line())
    }

    pub fn send_raw(&mut self, line: &[u8]) -> io::Result<()> {
        self.writer.write_all(line)
    }

    pub fn recv(&mut self) -> io::Result<Msg> {
        match self.backlog.pop_front() {
            Some(msg) => Ok(msg),
            None => self.read(),
        }
    }

    pub fn recv_timeout(&mut self, wait: Duration) -> io::Result<Option<Msg>> {
        if let Some(msg) = self.backlog.pop_front() {
            return Ok(Some(msg));
        }
        self.reader
            .get_ref()
            .set_read_timeout(Some(wait.max(SHORTEST_READ_TIMEOUT)))?;
        let read = self.read();
        self.reader.get_ref().set_read_timeout(None)?;
        match read {
            Ok(msg) => Ok(Some(msg)),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    pub fn sub(&mut self, topics: &[&str]) -> io::Result<Result<(), CallError>> {
        let id = self.fresh_id();
        self.send(&ToCore::Sub {
            id: Some(id.clone()),
            topics: topics.iter().map(ToString::to_string).collect(),
        })?;
        Ok(self.reply(&id)?.map(|_| ()))
    }

    pub fn unsub(&mut self, topics: &[&str]) -> io::Result<()> {
        self.send(&ToCore::Unsub {
            id: None,
            topics: topics.iter().map(ToString::to_string).collect(),
        })
    }

    pub fn call(&mut self, verb: &str, args: Value) -> io::Result<Result<Value, CallError>> {
        let id = self.fresh_id();
        self.send(&ToCore::Cmd {
            id: Some(id.clone()),
            verb: verb.into(),
            args,
        })?;
        self.reply(&id)
    }

    pub fn fire(&mut self, verb: &str, args: Value) -> io::Result<()> {
        self.send(&ToCore::Cmd {
            id: None,
            verb: verb.into(),
            args,
        })
    }

    pub fn reply(&mut self, id: &str) -> io::Result<Result<Value, CallError>> {
        loop {
            match self.read()? {
                FromCore::Ok { id: got, data } if got == id => return Ok(Ok(data.into_owned())),
                FromCore::Err {
                    id: Some(got),
                    code,
                    msg,
                    detail,
                } if got == id => {
                    return Ok(Err(CallError {
                        code: code.into(),
                        msg: msg.into(),
                        detail: detail.map(Cow::into_owned),
                    }));
                }
                FromCore::Bye { why, .. } => {
                    return Err(io::Error::new(
                        io::ErrorKind::ConnectionAborted,
                        format!("bye: {why}"),
                    ));
                }
                other => self.backlog.push_back(other),
            }
        }
    }

    pub fn wait_for(
        &mut self,
        limit: Duration,
        mut wanted: impl FnMut(&Msg) -> bool,
    ) -> io::Result<Msg> {
        let deadline = Instant::now() + limit;
        let mut passed_over = VecDeque::new();
        let found = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "nothing matched in time",
                ));
            }
            match self.recv_timeout(left) {
                Ok(Some(msg)) if wanted(&msg) => break Ok(msg),
                Ok(Some(msg)) => passed_over.push_back(msg),
                Ok(None) => {}
                Err(error) => break Err(error),
            }
        };
        while let Some(msg) = passed_over.pop_back() {
            self.backlog.push_front(msg);
        }
        found
    }

    fn fresh_id(&mut self) -> String {
        self.next_id += 1;
        format!("c{}", self.next_id)
    }

    fn read(&mut self) -> io::Result<Msg> {
        if !line::read_line(&mut self.reader, &mut self.line_buffer)? {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "core closed the connection",
            ));
        }
        let msg = serde_json::from_slice(&self.line_buffer)
            .map_err(|error| invalid(format!("bad line from core: {error}")));
        self.line_buffer.clear();
        msg
    }

    #[must_use]
    pub fn stream(&self) -> &UnixStream {
        self.reader.get_ref()
    }
}

fn invalid(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}
