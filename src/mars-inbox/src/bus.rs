//! The one shape every service has on the session bus, so the shell never learns a
//! protocol: `org.mars.Inbox.<Service>` at `/org/mars/Inbox`, interface `org.mars.Inbox1`.
//!
//!   State        "starting" | "pairing" | "connecting" | "connected" | "logged-out"
//!   PairingCode  what to draw as a QR code while pairing, else empty
//!   Account      who is signed in ("+91 98..."), once known
//!   Unread       chats with something unread, neither muted nor archived
//!   Call         the call there is right now (see `Call`), all empty for none
//!
//!   ListChats(limit, search)  GetChat(id)  ListMessages(chat, before, limit)
//!   Send(chat, text, reply_to) -> id      MarkRead(chat)      Viewing(chat)
//!   SendFile(chat, path, caption) -> id   React(chat, message, emoji)
//!   Media(chat, message) -> file          MoreHistory(chat)   Logout()
//!   Stream(chat, message) -> (file, whole, checked): a video's file as it grows
//!   Edit(chat, message, text)   Delete(chat, message, for_everyone)
//!   Forward(chat, message, to) -> id    Typing(chat, what): "typing", "recording" or ""
//!   Record(chat): starts a voice message   StopRecording(send) -> id (empty when dropped)
//!   StartCall(chat)   Answer()   HangUp() (also declines)   Mute(muted)
//!   ListArchived(limit)   Pin(chat, pinned)   MuteChat(chat, until): s, 0 unmuted, -1 for ever
//!   Archive(chat, archived)   MarkUnread(chat)
//!   Members(chat) -> [(id, name)]: a group's, to mention ("@" and the id's first part)
//!
//!   Progress(chat, message, done, total): bytes of a message's media fetched so far
//!     (0, 0: the fetch stopped, it failed); the message comes again once it is whole
//!   Checked(chat, message, upto): bytes from its start checked, so playable (Stream)
//!   Message(chat, message): new, or the same id again when it changed (an edit, its media)
//!   ChatChanged(chat)   Status(chat, message, status)   Deleted(chat, message)
//!   History(chat): older messages arrived (empty: of many chats)
//!   Open(chat): a notification was clicked; the shell shows that chat
//!   Activity(chat, who, what): someone there is "typing", "recording", or stopped ("")
//!   Presence(chat, online, last_seen): the person of the chat on screen came or went

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use anyhow::{Result, bail};
use futures_util::StreamExt;
use log::{info, warn};
use zbus::Connection;
use zbus::fdo::{self, RequestNameFlags};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

use crate::store::{Chat, Shown, Store};

const PATH: &str = "/org/mars/Inbox";

/// The call there is right now; all empty when there is none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Call {
    pub id: String,
    pub chat: String,
    pub name: String,
    pub picture: String,
    /// "ringing" (theirs, yours to answer), "calling" (yours, not answered yet),
    /// "connecting", "active".
    pub state: String,
    pub incoming: bool,
    pub video: bool,
    /// Your microphone is off.
    pub muted: bool,
    /// When it started ringing, then when it connected (s).
    pub since: i64,
}

impl Call {
    /// As the bus carries it: a dict (a property can't be a struct of our own).
    fn dict(self) -> HashMap<String, OwnedValue> {
        let fields: [(&str, Value); 9] = [
            ("id", self.id.into()),
            ("chat", self.chat.into()),
            ("name", self.name.into()),
            ("picture", self.picture.into()),
            ("state", self.state.into()),
            ("incoming", self.incoming.into()),
            ("video", self.video.into()),
            ("muted", self.muted.into()),
            ("since", self.since.into()),
        ];
        fields
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_string(), value.try_into_owned().ok()?)))
            .collect()
    }
}

pub type Reply<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// What only the service itself can do.
pub trait Backend: Send + Sync + 'static {
    /// Sends a text (answering `reply_to`, a message id, unless empty); returns the new message's id.
    fn send<'a>(&'a self, chat: &'a str, text: &'a str, reply_to: &'a str) -> Reply<'a, String>;
    /// Sends a file from disk (a photo with `caption`, a document under its name); returns the new message's id.
    fn send_file<'a>(&'a self, chat: &'a str, path: &'a str, caption: &'a str) -> Reply<'a, String>;
    /// Tells the service the chat has been read.
    fn mark_read<'a>(&'a self, chat: &'a str) -> Reply<'a, ()>;
    /// The chat's picture as a file, or empty.
    fn picture(&self, chat: &str) -> String;
    /// Starts fetching a video (or joins the fetch under way) and says at once where its
    /// file grows, whether it is whole already, and whether it is checked as it comes
    /// (the `Checked` signal says how far may be played).
    fn stream<'a>(&'a self, _chat: &'a str, _message: &'a str) -> Reply<'a, (String, bool, bool)> {
        Box::pin(async { bail!("this service can't play a file before it is whole") })
    }
    /// Fetches a message's picture or file and returns where it is.
    fn media<'a>(&'a self, chat: &'a str, message: &'a str) -> Reply<'a, String>;
    /// The chat on screen right now (empty for none): it needs no notification.
    fn viewing(&self, chat: &str);
    /// Asks the service for messages older than the ones we hold of this chat; they
    /// arrive later, announced by the History signal.
    fn more_history<'a>(&'a self, chat: &'a str) -> Reply<'a, ()>;
    /// Signs out for good: the account forgets this device.
    fn logout(&self) -> Reply<'_, ()>;

    /// Fills in what only the service can tell of a message (a photo's size and preview).
    fn dress(&self, _chat: &str, _message: &mut Shown) {}
    /// A chat the search names that isn't one yet (a phone number typed in), to start.
    fn address(&self, _search: &str) -> Option<Chat> {
        None
    }
    /// A group's members but you, as (id, name): whom a message can mention. A mention is
    /// written into the text as "@" and the first part of their id.
    fn members<'a>(&'a self, _chat: &'a str) -> Reply<'a, Vec<(String, String)>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn pin<'a>(&'a self, _chat: &'a str, _pinned: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't pin chats") })
    }
    /// Silences a chat until `until` (s), for ever (-1), or no more (0).
    fn mute_chat<'a>(&'a self, _chat: &'a str, _until: i64) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't mute chats") })
    }
    fn archive<'a>(&'a self, _chat: &'a str, _archived: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't archive chats") })
    }
    fn mark_unread<'a>(&'a self, _chat: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't mark chats unread") })
    }

    /// Answers a message with an emoji (an empty one takes yours back).
    fn react<'a>(&'a self, _chat: &'a str, _message: &'a str, _emoji: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no reactions") })
    }

    /// Changes the text of one of our own messages.
    fn edit<'a>(&'a self, _chat: &'a str, _message: &'a str, _text: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't change a sent message") })
    }
    /// Removes a message: for everyone (our own), or only from our own devices.
    fn delete<'a>(&'a self, _chat: &'a str, _message: &'a str, _everyone: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't delete messages") })
    }
    /// Sends a message on to another chat; returns the new message's id.
    fn forward<'a>(&'a self, _chat: &'a str, _message: &'a str, _to: &'a str) -> Reply<'a, String> {
        Box::pin(async { bail!("this service can't forward messages") })
    }
    /// What we are doing in the chat right now: "typing", "recording", or "" for neither.
    fn typing<'a>(&'a self, _chat: &'a str, _what: &'a str) -> Reply<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    /// Starts recording a voice message for the chat.
    fn record<'a>(&'a self, _chat: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no voice messages") })
    }
    /// Ends the recording, and sends it or drops it; the new message's id, empty when dropped.
    fn stop_recording(&self, _send: bool) -> Reply<'_, String> {
        Box::pin(async { bail!("this service has no voice messages") })
    }

    // Calls, for a service that has them.
    fn call(&self) -> Call {
        Call::default()
    }
    fn start_call<'a>(&'a self, _chat: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no calls") })
    }
    fn answer(&self) -> Reply<'_, ()> {
        Box::pin(async { bail!("this service has no calls") })
    }
    /// Declines a call that's ringing, hangs up any other.
    fn hang_up(&self) -> Reply<'_, ()> {
        Box::pin(async { bail!("this service has no calls") })
    }
    fn mute<'a>(&'a self, _muted: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no calls") })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Starting,
    Pairing,
    Connecting,
    Connected,
    LoggedOut,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            State::Starting => "starting",
            State::Pairing => "pairing",
            State::Connecting => "connecting",
            State::Connected => "connected",
            State::LoggedOut => "logged-out",
        }
    }
}

struct Said {
    state: State,
    pairing_code: String,
    account: String,
}

struct Inbox {
    store: Arc<Store>,
    backend: Arc<dyn Backend>,
    said: Arc<Mutex<Said>>,
}

fn failed(e: anyhow::Error) -> fdo::Error {
    fdo::Error::Failed(e.to_string())
}

#[zbus::interface(name = "org.mars.Inbox1")]
impl Inbox {
    /// Chats, most recent first; `search` narrows them to names holding it.
    async fn list_chats(&self, limit: u32, search: &str) -> fdo::Result<Vec<Chat>> {
        let mut chats = self.store.chats(limit, search).map_err(failed)?;
        if let Some(new) = self.backend.address(search)
            && !chats.iter().any(|chat| chat.id == new.id)
        {
            chats.insert(0, new);
        }
        for chat in &mut chats {
            chat.picture = self.backend.picture(&chat.id);
        }
        Ok(chats)
    }

    /// The archived chats, most recent first.
    async fn list_archived(&self, limit: u32) -> fdo::Result<Vec<Chat>> {
        let mut chats = self.store.archived(limit).map_err(failed)?;
        for chat in &mut chats {
            chat.picture = self.backend.picture(&chat.id);
        }
        Ok(chats)
    }

    async fn members(&self, chat: &str) -> fdo::Result<Vec<(String, String)>> {
        self.backend.members(chat).await.map_err(failed)
    }

    async fn pin(&self, chat: &str, pinned: bool) -> fdo::Result<()> {
        self.backend.pin(chat, pinned).await.map_err(failed)
    }

    async fn mute_chat(&self, chat: &str, until: i64) -> fdo::Result<()> {
        self.backend.mute_chat(chat, until).await.map_err(failed)
    }

    async fn archive(&self, chat: &str, archived: bool) -> fdo::Result<()> {
        self.backend.archive(chat, archived).await.map_err(failed)
    }

    async fn mark_unread(&self, chat: &str) -> fdo::Result<()> {
        self.backend.mark_unread(chat).await.map_err(failed)
    }

    /// One chat; an empty dict if there is none by that id.
    async fn get_chat(&self, chat: &str) -> fdo::Result<Chat> {
        let mut found = self.store.chat(chat).map_err(failed)?.unwrap_or_default();
        if !found.id.is_empty() {
            found.picture = self.backend.picture(chat);
        }
        Ok(found)
    }

    /// Up to `limit` messages before `before` (seconds; 0 for the newest), oldest first.
    async fn list_messages(&self, chat: &str, before: i64, limit: u32) -> fdo::Result<Vec<Shown>> {
        let mut messages = self.store.messages(chat, before, limit).map_err(failed)?;
        for message in &mut messages {
            self.backend.dress(chat, message);
        }
        Ok(messages)
    }

    async fn send(&self, chat: &str, text: &str, reply_to: &str) -> fdo::Result<String> {
        self.backend.send(chat, text, reply_to).await.map_err(failed)
    }

    async fn send_file(&self, chat: &str, path: &str, caption: &str) -> fdo::Result<String> {
        self.backend.send_file(chat, path, caption).await.map_err(failed)
    }

    async fn react(&self, chat: &str, message: &str, emoji: &str) -> fdo::Result<()> {
        self.backend.react(chat, message, emoji).await.map_err(failed)
    }

    async fn edit(&self, chat: &str, message: &str, text: &str) -> fdo::Result<()> {
        self.backend.edit(chat, message, text).await.map_err(failed)
    }

    async fn delete(&self, chat: &str, message: &str, everyone: bool) -> fdo::Result<()> {
        self.backend.delete(chat, message, everyone).await.map_err(failed)
    }

    async fn forward(&self, chat: &str, message: &str, to: &str) -> fdo::Result<String> {
        self.backend.forward(chat, message, to).await.map_err(failed)
    }

    async fn typing(&self, chat: &str, what: &str) -> fdo::Result<()> {
        self.backend.typing(chat, what).await.map_err(failed)
    }

    async fn record(&self, chat: &str) -> fdo::Result<()> {
        self.backend.record(chat).await.map_err(failed)
    }

    async fn stop_recording(&self, send: bool) -> fdo::Result<String> {
        self.backend.stop_recording(send).await.map_err(failed)
    }

    async fn mark_read(&self, chat: &str) -> fdo::Result<()> {
        self.backend.mark_read(chat).await.map_err(failed)
    }

    async fn viewing(&self, chat: &str) {
        self.backend.viewing(chat);
    }

    async fn media(&self, chat: &str, message: &str) -> fdo::Result<String> {
        self.backend.media(chat, message).await.map_err(failed)
    }

    async fn stream(&self, chat: &str, message: &str) -> fdo::Result<(String, bool, bool)> {
        self.backend.stream(chat, message).await.map_err(failed)
    }

    async fn more_history(&self, chat: &str) -> fdo::Result<()> {
        self.backend.more_history(chat).await.map_err(failed)
    }

    async fn logout(&self) -> fdo::Result<()> {
        self.backend.logout().await.map_err(failed)
    }

    async fn start_call(&self, chat: &str) -> fdo::Result<()> {
        self.backend.start_call(chat).await.map_err(failed)
    }

    async fn answer(&self) -> fdo::Result<()> {
        self.backend.answer().await.map_err(failed)
    }

    async fn hang_up(&self) -> fdo::Result<()> {
        self.backend.hang_up().await.map_err(failed)
    }

    async fn mute(&self, muted: bool) -> fdo::Result<()> {
        self.backend.mute(muted).await.map_err(failed)
    }

    #[zbus(property)]
    async fn call(&self) -> HashMap<String, OwnedValue> {
        self.backend.call().dict()
    }

    #[zbus(property)]
    async fn state(&self) -> String {
        self.said.lock().unwrap().state.as_str().to_string()
    }

    #[zbus(property)]
    async fn pairing_code(&self) -> String {
        self.said.lock().unwrap().pairing_code.clone()
    }

    #[zbus(property)]
    async fn account(&self) -> String {
        self.said.lock().unwrap().account.clone()
    }

    #[zbus(property)]
    async fn unread(&self) -> u32 {
        self.store.unread()
    }

    #[zbus(signal)]
    async fn message(emitter: &SignalEmitter<'_>, chat: &str, message: Shown) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn chat_changed(emitter: &SignalEmitter<'_>, chat: Chat) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status(emitter: &SignalEmitter<'_>, chat: &str, message: &str, status: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn progress(emitter: &SignalEmitter<'_>, chat: &str, message: &str, done: u64, total: u64)
    -> zbus::Result<()>;

    #[zbus(signal)]
    async fn checked(emitter: &SignalEmitter<'_>, chat: &str, message: &str, upto: u64) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn deleted(emitter: &SignalEmitter<'_>, chat: &str, message: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn history(emitter: &SignalEmitter<'_>, chat: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn open(emitter: &SignalEmitter<'_>, chat: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn activity(emitter: &SignalEmitter<'_>, chat: &str, who: &str, what: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn presence(emitter: &SignalEmitter<'_>, chat: &str, online: bool, last_seen: i64) -> zbus::Result<()>;
}

/// The service's seat on the bus, and how it announces what happened.
pub struct Bus {
    bus: Connection,
    store: Arc<Store>,
    backend: Arc<dyn Backend>,
    said: Arc<Mutex<Said>>,
}

macro_rules! tell {
    ($self:ident, |$inbox:ident| $body:expr) => {{
        let told = async {
            let $inbox = $self.bus.object_server().interface::<_, Inbox>(PATH).await?;
            $body
        };
        let told: zbus::Result<()> = told.await;
        if let Err(e) = told {
            warn!("bus: {e}");
        }
    }};
}

impl Bus {
    /// `service` as in the bus name: "WhatsApp".
    pub async fn start(service: &str, store: Arc<Store>, backend: Arc<dyn Backend>) -> Result<Self> {
        let said = Arc::new(Mutex::new(Said {
            state: State::Starting,
            pairing_code: String::new(),
            account: String::new(),
        }));
        let inbox = Inbox { store: store.clone(), backend: backend.clone(), said: said.clone() };
        let bus = zbus::connection::Builder::session()?.serve_at(PATH, inbox)?.build().await?;
        // One daemon per service: a new one takes the name, and the one that had it steps
        // down (a unit starting while a hand-started one runs, a restart that overlaps).
        let name = format!("org.mars.Inbox.{service}");
        let flags = RequestNameFlags::AllowReplacement | RequestNameFlags::ReplaceExisting | RequestNameFlags::DoNotQueue;
        bus.request_name_with_flags(name.as_str(), flags).await?;
        let dbus = fdo::DBusProxy::new(&bus).await?;
        let mut lost = dbus.receive_name_lost().await?;
        tokio::spawn(async move {
            while let Some(signal) = lost.next().await {
                if signal.args().is_ok_and(|args| args.name.as_str() == name) {
                    info!("another {name} started; leaving it the service");
                    std::process::exit(0);
                }
            }
        });
        Ok(Self { bus, store, backend, said })
    }

    /// Where the service stands; `code` is what to scan while pairing.
    pub async fn set_state(&self, state: State, code: &str) {
        {
            let mut said = self.said.lock().unwrap();
            if said.state == state && said.pairing_code == code {
                return;
            }
            said.state = state;
            said.pairing_code = code.to_string();
        }
        tell!(self, |inbox| {
            let it = inbox.get().await;
            it.state_changed(inbox.signal_emitter()).await?;
            it.pairing_code_changed(inbox.signal_emitter()).await
        });
    }

    pub async fn set_account(&self, account: &str) {
        {
            let mut said = self.said.lock().unwrap();
            if said.account == account {
                return;
            }
            said.account = account.to_string();
        }
        tell!(self, |inbox| inbox.get().await.account_changed(inbox.signal_emitter()).await);
    }

    /// A message was added to `chat`: say so, and say what the chat looks like now.
    pub async fn message(&self, chat: &str, mut message: Shown) {
        self.backend.dress(chat, &mut message);
        tell!(self, |inbox| Inbox::message(inbox.signal_emitter(), chat, message).await);
        self.chat_changed(chat).await;
    }

    /// One of our messages got further (or a message's text or media changed: `status` as it is).
    pub async fn status(&self, chat: &str, message: &str, status: u32) {
        tell!(self, |inbox| Inbox::status(inbox.signal_emitter(), chat, message, status).await);
    }

    /// Something about `chat` changed (unread, name, last line).
    pub async fn chat_changed(&self, chat: &str) {
        let Ok(Some(mut row)) = self.store.chat(chat) else {
            return self.unread_changed().await;
        };
        row.picture = self.backend.picture(chat);
        tell!(self, |inbox| {
            Inbox::chat_changed(inbox.signal_emitter(), row).await?;
            inbox.get().await.unread_changed(inbox.signal_emitter()).await
        });
    }

    pub async fn unread_changed(&self) {
        tell!(self, |inbox| inbox.get().await.unread_changed(inbox.signal_emitter()).await);
    }

    /// So much of a message's media has come (bytes, of `total`).
    pub async fn progress(&self, chat: &str, message: &str, done: u64, total: u64) {
        tell!(self, |inbox| Inbox::progress(inbox.signal_emitter(), chat, message, done, total).await);
    }

    /// So much of a message's file (from its start) is checked: it may be played.
    pub async fn checked(&self, chat: &str, message: &str, upto: u64) {
        tell!(self, |inbox| Inbox::checked(inbox.signal_emitter(), chat, message, upto).await);
    }

    /// A message is gone (deleted for everyone).
    pub async fn deleted(&self, chat: &str, message: &str) {
        tell!(self, |inbox| Inbox::deleted(inbox.signal_emitter(), chat, message).await);
    }

    /// Older messages of `chat` arrived (empty: of many chats; lists are worth reloading).
    pub async fn history(&self, chat: &str) {
        tell!(self, |inbox| Inbox::history(inbox.signal_emitter(), chat).await);
    }

    /// The call began, changed or ended.
    pub async fn call_changed(&self) {
        tell!(self, |inbox| inbox.get().await.call_changed(inbox.signal_emitter()).await);
    }

    /// Someone in `chat` started typing or recording, or stopped (`what` empty).
    pub async fn activity(&self, chat: &str, who: &str, what: &str) {
        tell!(self, |inbox| Inbox::activity(inbox.signal_emitter(), chat, who, what).await);
    }

    /// The person of `chat` is online, or was last at `last_seen` (s; 0 when they don't say).
    pub async fn presence(&self, chat: &str, online: bool, last_seen: i64) {
        tell!(self, |inbox| Inbox::presence(inbox.signal_emitter(), chat, online, last_seen).await);
    }

    /// Ask whatever shows the inbox to show this chat.
    pub async fn open(&self, chat: &str) {
        tell!(self, |inbox| Inbox::open(inbox.signal_emitter(), chat).await);
    }
}
