use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::mpsc;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::jump;
use super::link::Message;
use super::link::RemoteFile;
use super::link::keep_link;
use super::session::Session;
use super::session::shown_in_list;
use super::windows::WindowEvent;
use super::windows::watch_windows;
use crate::module::Ctx;
use crate::modules::hypr::socket;

const WINDOWS_SETTLE: Duration = Duration::from_millis(500);
const REMOTE_TITLE_MARK: &str = "[SSH: ";
const SESSION_ID_KEY: &str = r#""sessionId":""#;

#[derive(Clone, Debug)]
pub(super) struct RemoteTail {
    pub version: u64,
    pub lines: Arc<[u8]>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Effect {
    Nothing,
    SessionsChanged,
    TailChanged,
}

struct Link {
    task: JoinHandle<()>,
    files: Vec<RemoteFile>,
    tails: HashMap<String, RemoteTail>,
}

pub(super) struct Remotes {
    links: HashMap<String, Link>,
    window_addresses: HashSet<String>,
    next_version: u64,
    messages_to_self: UnboundedSender<Message>,
    pub messages: UnboundedReceiver<Message>,
    pub window_events: UnboundedReceiver<WindowEvent>,
    pub look_at: Option<Instant>,
    window_watch: Option<JoinHandle<()>>,
}

impl Remotes {
    pub(super) fn new(ctx: &Ctx) -> Remotes {
        let (messages_to_self, messages) = mpsc::unbounded_channel();
        let (window_events_out, window_events) = mpsc::unbounded_channel();
        let window_watch = ctx
            .acting()
            .ok()
            .map(|()| ctx.spawn(watch_windows(window_events_out)));
        Remotes {
            links: HashMap::new(),
            window_addresses: HashSet::new(),
            next_version: 1,
            messages_to_self,
            messages,
            window_events,
            look_at: None,
            window_watch,
        }
    }

    pub(super) fn on_window_event(&mut self, event: &WindowEvent) {
        let look = match event {
            WindowEvent::Connected => true,
            WindowEvent::Opened { class } => jump::is_vscode_class(class),
            WindowEvent::Retitled { address, title } => {
                title.contains(REMOTE_TITLE_MARK)
                    || self.window_addresses.contains(&hex_address(address))
            }
            WindowEvent::Closed { address } => {
                self.window_addresses.contains(&hex_address(address))
            }
        };
        if look {
            self.look_at.get_or_insert(Instant::now() + WINDOWS_SETTLE);
        }
    }

    pub(super) async fn look(&mut self, ctx: &Ctx) -> Effect {
        self.look_at = None;
        let clients = socket::query("clients").await.unwrap_or(Value::Null);
        let mut hosts = HashSet::new();
        let mut addresses = HashSet::new();
        for window in clients.as_array().into_iter().flatten() {
            let host = jump::remote_host(jump::window_title(window));
            if !jump::is_vscode(window) || host.is_empty() || host.starts_with('-') {
                continue;
            }
            addresses.extend(
                window
                    .get("address")
                    .and_then(Value::as_str)
                    .map(String::from),
            );
            hosts.insert(host);
        }
        self.window_addresses = addresses;
        let mut effect = Effect::Nothing;
        self.links.retain(|host, link| {
            let keep = hosts.contains(host);
            if !keep {
                link.task.abort();
                if !link.files.is_empty() {
                    effect = Effect::SessionsChanged;
                }
            }
            keep
        });
        for host in hosts {
            if self.links.contains_key(&host) {
                continue;
            }
            let task = ctx.spawn(keep_link(host.clone(), self.messages_to_self.clone()));
            let link = Link {
                task,
                files: Vec::new(),
                tails: HashMap::new(),
            };
            self.links.insert(host, link);
        }
        effect
    }

    pub(super) fn apply(&mut self, message: Message) -> Effect {
        match message {
            Message::Files { host, files } => {
                let Some(link) = self.links.get_mut(&host) else {
                    return Effect::Nothing;
                };
                let live: HashSet<&str> = files
                    .iter()
                    .flat_map(|file| session_ids_in(&file.body))
                    .collect();
                link.tails.retain(|id, _| live.contains(id.as_str()));
                link.files = files;
                Effect::SessionsChanged
            }
            Message::Tail { host, id, lines } => {
                let Some(link) = self.links.get_mut(&host) else {
                    return Effect::Nothing;
                };
                let version = self.next_version;
                self.next_version += 1;
                let lines = Arc::from(lines);
                match link.tails.insert(id, RemoteTail { version, lines }) {
                    Some(_) => Effect::TailChanged,
                    None => Effect::SessionsChanged,
                }
            }
            Message::Ended { host } => match self.links.get_mut(&host) {
                Some(link) if !link.files.is_empty() => {
                    link.files.clear();
                    Effect::SessionsChanged
                }
                _ => Effect::Nothing,
            },
        }
    }

    #[must_use]
    pub(super) fn sessions(&self) -> Vec<Session> {
        let files = self
            .links
            .iter()
            .flat_map(|(host, link)| link.files.iter().map(move |file| (host, file)));
        files
            .filter_map(|(host, file)| {
                let json: Value = serde_json::from_str(&file.body).ok()?;
                let mut session = Session::parse(&json)?;
                let started_there = !file.start.is_empty()
                    && (session.proc_start.is_empty() || session.proc_start == file.start);
                if !shown_in_list(&json) || !started_there {
                    return None;
                }
                session.host.clone_from(host);
                Some(session)
            })
            .collect()
    }

    #[must_use]
    pub(super) fn tail(&self, host: &str, id: &str) -> Option<RemoteTail> {
        self.links.get(host)?.tails.get(id).cloned()
    }

    pub(super) fn stop(&mut self) {
        for link in self.links.values() {
            link.task.abort();
        }
        if let Some(watch) = &self.window_watch {
            watch.abort();
        }
    }
}

impl Drop for Remotes {
    fn drop(&mut self) {
        self.stop();
    }
}

fn hex_address(address: &str) -> String {
    let address = address.trim();
    if address.starts_with("0x") {
        address.to_string()
    } else {
        format!("0x{address}")
    }
}

fn session_ids_in(body: &str) -> Vec<&str> {
    let mut ids = Vec::new();
    let mut rest = body;
    while let Some((_, after)) = rest.split_once(SESSION_ID_KEY) {
        let Some((id, more)) = after.split_once('"') else {
            break;
        };
        if !id.is_empty() {
            ids.push(id);
        }
        rest = more;
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_address_gets_its_hex_prefix() {
        assert_eq!(hex_address("55d4"), "0x55d4");
        assert_eq!(hex_address(" 0x55d4"), "0x55d4");
    }

    #[test]
    fn session_ids_are_found_in_a_session_file() {
        let body = r#"{"pid":1,"sessionId":"abc","x":{"sessionId":"def"}}"#;
        assert_eq!(session_ids_in(body), ["abc", "def"]);
        assert!(session_ids_in("{}").is_empty());
    }
}
