//! The one shape every service has on the session bus, so the shell never learns a
//! protocol: `org.mars.Inbox.<Service>` at `/org/mars/Inbox`, interface `org.mars.Inbox1`.
//!
//!   State        "starting" | "pairing" | "password" | "sign-in" | "connecting" | "connected" | "logged-out"
//!   PairingCode  what to draw as a QR code while pairing; the password's hint while
//!                "password" (the account has two-step verification: `Password(text)`);
//!                the address last used while "sign-in" (a mail account: `SignIn(address, password)`)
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
//!   Press(chat, message, row, col) -> what the bot answered: one of a message's `buttons`
//!   Reply(chat, message, text, everyone, files) -> id: a mail's answer, to its sender or to all
//!   Attachment(chat, message, index) -> file      Original(chat, message) -> file (a mail as sent)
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

use crate::store::{Chat, Receipt, Shown, Store};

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
    /// Your camera is on; theirs is (their video is coming).
    pub camera: bool,
    pub their_video: bool,
    /// Where the shell reads the call's video (H.264 as it travels; see whatsapp/video.rs):
    /// theirs, and yours (to show you yourself). Empty without video.
    pub video_in: String,
    pub video_out: String,
    /// Their picture is to be shown turned this many quarter turns (their phone's way up).
    pub turned: u8,
    /// What's wrong with your camera: "" nothing, "off" (switched off with the camera key),
    /// "silent" (on, and no picture has come).
    pub camera_note: String,
    /// A screen (or a window) of yours is shared, in your camera's place.
    pub sharing: bool,
    /// A group call: who's in it (but you) as (id, name, state: "connected", "ringing"…,
    /// hand raised), your own hand raised, and the pictures of those whose camera is on as
    /// (id, pipe, quarter turns): each its own pipe of H.264 (video_in is a two-person call's).
    pub group: bool,
    pub people: Vec<(String, String, String, bool)>,
    pub hand: bool,
    pub pictures: Vec<(String, String, u8)>,
}

impl Call {
    /// As the bus carries it: a dict (a property can't be a struct of our own).
    fn dict(self) -> HashMap<String, OwnedValue> {
        let fields: [(&str, Value); 20] = [
            ("id", self.id.into()),
            ("chat", self.chat.into()),
            ("name", self.name.into()),
            ("picture", self.picture.into()),
            ("state", self.state.into()),
            ("incoming", self.incoming.into()),
            ("video", self.video.into()),
            ("muted", self.muted.into()),
            ("since", self.since.into()),
            ("camera", self.camera.into()),
            ("their_video", self.their_video.into()),
            ("video_in", self.video_in.into()),
            ("video_out", self.video_out.into()),
            ("turned", self.turned.into()),
            ("camera_note", self.camera_note.into()),
            ("sharing", self.sharing.into()),
            ("group", self.group.into()),
            ("people", self.people.into()),
            ("hand", self.hand.into()),
            ("pictures", self.pictures.into()),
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
    /// The same, with a link's preview (`preview`: when the text has a link) or without.
    fn send_text<'a>(&'a self, chat: &'a str, text: &'a str, reply_to: &'a str, _preview: bool) -> Reply<'a, String> {
        self.send(chat, text, reply_to)
    }
    /// The preview a link in a message would go with (title empty: none).
    fn link_preview<'a>(&'a self, _url: &'a str) -> Reply<'a, Shown> {
        Box::pin(async { Ok(Shown::default()) })
    }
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
    /// Fetches a message's picture or file and returns where it is: it's on screen (where
    /// a photo or a sticker is gone from the server, the phone is asked once to send it again).
    fn media<'a>(&'a self, chat: &'a str, message: &'a str) -> Reply<'a, String>;
    /// The same, asked for by you (opened): where it's gone from the server, the phone is
    /// asked to send it again.
    fn media_asked<'a>(&'a self, chat: &'a str, message: &'a str) -> Reply<'a, String> {
        self.media(chat, message)
    }
    /// The chat on screen right now (empty for none): it needs no notification.
    fn viewing(&self, chat: &str);
    /// Asks the service for messages older than the ones we hold of this chat; they
    /// arrive later, announced by the History signal.
    fn more_history<'a>(&'a self, chat: &'a str) -> Reply<'a, ()>;
    /// A forum's topics, General first: (id, title, unread).
    fn topics<'a>(&'a self, _chat: &'a str) -> Reply<'a, Vec<(u32, String, u32)>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// The topic of a forum shown now (0: all of it): its newest messages are fetched (the
    /// History signal says when), older ones on MoreHistory, and what's sent goes there.
    fn viewing_topic<'a>(&'a self, _chat: &'a str, _topic: u32) -> Reply<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    /// The account's folders of chats, in its order: (id, title, chats waiting to be read).
    fn folders<'a>(&'a self) -> Reply<'a, Vec<(u32, String, u32)>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// A folder's chats, its pinned ones first, then the newest.
    fn folder_chats<'a>(&'a self, _folder: u32) -> Reply<'a, Vec<Chat>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// Signs out for good: the account forgets this device.
    fn logout(&self) -> Reply<'_, ()>;
    /// The account's two-step verification password, asked for while State is "password".
    fn password<'a>(&'a self, _password: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no password to sign in with") })
    }
    /// An address and its password, asked for while State is "sign-in"; the error's words
    /// say what to change.
    fn sign_in<'a>(&'a self, _address: &'a str, _password: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service doesn't sign in with an address") })
    }
    /// Answers a mail (`message`; empty: the thread's newest from someone else) to its
    /// sender, or with `everyone` to all it went to; returns the answer's id.
    fn reply<'a>(&'a self, _chat: &'a str, _message: &'a str, _text: &'a str, _everyone: bool, _files: &'a [String]) -> Reply<'a, String> {
        Box::pin(async { bail!("this service has no mail to answer") })
    }
    /// A mail's attachment (counted from 0) as a file.
    fn attachment<'a>(&'a self, _chat: &'a str, _message: &'a str, _index: u32) -> Reply<'a, String> {
        Box::pin(async { bail!("this service has no attachments") })
    }
    /// A mail as it was sent, as a page for the browser.
    fn original<'a>(&'a self, _chat: &'a str, _message: &'a str) -> Reply<'a, String> {
        Box::pin(async { bail!("this service has no mail") })
    }

    /// Fills in what only the service can tell of a message (a photo's size and preview).
    fn dress(&self, _chat: &str, _message: &mut Shown) {}
    /// A chat the search names that isn't one yet (a phone number typed in), to start.
    fn address(&self, _search: &str) -> Option<Chat> {
        None
    }
    /// Fetches matches the service holds but the store may not, into the store, before it
    /// is searched (`chat` empty: in every chat).
    fn search<'a>(&'a self, _chat: &'a str, _query: &'a str) -> Reply<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    /// A group's members but you, as (id, name): whom a message can mention. A mention is
    /// written into the text as "@" and the first part of their id.
    fn members<'a>(&'a self, _chat: &'a str) -> Reply<'a, Vec<(String, String)>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// Chooses `options` (by name) in a poll; none takes the vote back.
    fn vote<'a>(&'a self, _chat: &'a str, _message: &'a str, _options: &'a [String]) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no polls") })
    }
    /// Asks a poll (`selectable`: how many may be chosen, 0 any number); returns its id.
    fn send_poll<'a>(&'a self, _chat: &'a str, _question: &'a str, _options: &'a [String], _selectable: u32) -> Reply<'a, String> {
        Box::pin(async { bail!("this service has no polls") })
    }
    /// Presses a bot's button under a message (`row`, `col` of its `buttons`): what the bot
    /// answered, to show a moment (empty for nothing).
    fn press<'a>(&'a self, _chat: &'a str, _message: &'a str, _row: u32, _col: u32) -> Reply<'a, String> {
        Box::pin(async { bail!("this service has no buttons") })
    }
    /// Stars a message (keeps it among your starred ones), or unstars it.
    fn star<'a>(&'a self, _chat: &'a str, _message: &'a str, _starred: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no starred messages") })
    }
    /// Pins a message in its chat for `seconds` (a day, a week or 30 days), or (0) unpins it.
    fn pin_message<'a>(&'a self, _chat: &'a str, _message: &'a str, _seconds: u32) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't pin messages") })
    }
    /// The messages pinned in a chat now, the latest pinned first: (id, its line).
    fn pins<'a>(&'a self, _chat: &'a str) -> Reply<'a, Vec<(String, String)>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// Shares a person (a chat's id) in a chat, as a contact card.
    fn send_contact<'a>(&'a self, _chat: &'a str, _person: &'a str) -> Reply<'a, String> {
        Box::pin(async { bail!("this service can't share contacts") })
    }
    /// Shares a place in a chat.
    fn send_place<'a>(
        &'a self,
        _chat: &'a str,
        _latitude: f64,
        _longitude: f64,
        _name: &'a str,
        _address: &'a str,
    ) -> Reply<'a, String> {
        Box::pin(async { bail!("this service can't share places") })
    }
    /// Who got one of our messages and when: (id, name, delivered, read, played; s, 0 not yet).
    fn message_info<'a>(&'a self, _chat: &'a str, _message: &'a str) -> Reply<'a, Vec<Receipt>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    // Status: posts are messages of the chat "status@broadcast" (ListMessages, Message,
    // Deleted, Media, MessageInfo for who saw one of yours), a day long.
    /// Someone's post was looked at (they're told, unless your read receipts are off).
    fn view_status<'a>(&'a self, _id: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no Status") })
    }
    /// Posts a line on a colour (0xRRGGBB) to whom your Status privacy says; its id.
    fn post_status<'a>(&'a self, _text: &'a str, _background: u32) -> Reply<'a, String> {
        Box::pin(async { bail!("this service has no Status") })
    }
    /// Posts a photo or video from disk, with a caption; its id.
    fn post_status_file<'a>(&'a self, _path: &'a str, _caption: &'a str) -> Reply<'a, String> {
        Box::pin(async { bail!("this service has no Status") })
    }
    fn delete_status<'a>(&'a self, _id: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no Status") })
    }
    /// Someone's Status, hidden from the list (muted) or shown again; on every device.
    fn mute_status<'a>(&'a self, _sender: &'a str, _muted: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't mute a Status") })
    }
    /// Whose Status is muted (their ids).
    fn muted_statuses<'a>(&'a self) -> Reply<'a, Vec<String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// A voice message of theirs was played here: the sender sees it as played.
    fn played<'a>(&'a self, _chat: &'a str, _message: &'a str) -> Reply<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    /// A chat's details: a person's about and number, a group's description and members.
    fn chat_info<'a>(&'a self, _chat: &'a str) -> Reply<'a, crate::store::ChatInfo> {
        Box::pin(async { bail!("this service has no details to show") })
    }
    fn block<'a>(&'a self, _chat: &'a str, _blocked: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't block") })
    }
    fn leave<'a>(&'a self, _chat: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't leave groups") })
    }
    fn invite_link<'a>(&'a self, _chat: &'a str, _reset: bool) -> Reply<'a, String> {
        Box::pin(async { bail!("this service has no invite links") })
    }
    /// Messages in the chat disappear after `seconds` (0: they stay).
    fn set_expiration<'a>(&'a self, _chat: &'a str, _seconds: u32) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no disappearing messages") })
    }
    /// A group admin's change to a member: "remove", "admin", "member".
    fn change_member<'a>(&'a self, _chat: &'a str, _member: &'a str, _what: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't change a group's members") })
    }
    /// A group's name (empty: as it is) and description (empty: none).
    fn describe_group<'a>(&'a self, _chat: &'a str, _subject: &'a str, _description: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service can't change a group") })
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
    /// Turns your camera on or off in the call there is (a voice call becomes a video call).
    fn camera<'a>(&'a self, _on: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no video calls") })
    }
    /// Your hand up (or down) in a group call.
    fn raise_hand<'a>(&'a self, _raised: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no group calls") })
    }
    /// An emoji for everyone in a group call to see a moment.
    fn call_react<'a>(&'a self, _emoji: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no group calls") })
    }
    /// Someone into the call (a call between two becomes a group call); one in it already
    /// who isn't on is rung again.
    fn add_to_call<'a>(&'a self, _person: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no group calls") })
    }
    /// Shares a screen or a window (chosen in the desktop's picker) in your camera's place,
    /// or stops.
    fn share_screen<'a>(&'a self, _on: bool) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no video calls") })
    }
    fn start_video_call<'a>(&'a self, _chat: &'a str) -> Reply<'a, ()> {
        Box::pin(async { bail!("this service has no video calls") })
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
    /// Scanned, and the account asks for its two-step verification password.
    Password,
    /// No account yet, or its password stopped working: an address and password are asked for.
    SignIn,
    Connecting,
    Connected,
    LoggedOut,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            State::Starting => "starting",
            State::Pairing => "pairing",
            State::Password => "password",
            State::SignIn => "sign-in",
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

    async fn send_text(&self, chat: &str, text: &str, reply_to: &str, preview: bool) -> fdo::Result<String> {
        self.backend.send_text(chat, text, reply_to, preview).await.map_err(failed)
    }

    async fn link_preview(&self, url: &str) -> fdo::Result<Shown> {
        self.backend.link_preview(url).await.map_err(failed)
    }

    async fn send_file(&self, chat: &str, path: &str, caption: &str) -> fdo::Result<String> {
        self.backend.send_file(chat, path, caption).await.map_err(failed)
    }

    async fn vote(&self, chat: &str, message: &str, options: Vec<String>) -> fdo::Result<()> {
        self.backend.vote(chat, message, &options).await.map_err(failed)
    }

    async fn send_poll(&self, chat: &str, question: &str, options: Vec<String>, selectable: u32) -> fdo::Result<String> {
        self.backend.send_poll(chat, question, &options, selectable).await.map_err(failed)
    }

    async fn press(&self, chat: &str, message: &str, row: u32, col: u32) -> fdo::Result<String> {
        self.backend.press(chat, message, row, col).await.map_err(failed)
    }

    /// Messages whose text has `query` in it, the newest first (`chat` empty: in every chat).
    async fn search(&self, chat: &str, query: &str, limit: u32) -> fdo::Result<Vec<(String, Shown)>> {
        if let Err(e) = self.backend.search(chat, query).await {
            warn!("searching the service for {query:?}: {e}");
        }
        let found = self.store.search(chat, query, limit.min(200)).map_err(failed)?;
        let mut out = Vec::with_capacity(found.len());
        for (chat, id) in found {
            if let Ok(Some(mut shown)) = self.store.message(&chat, &id) {
                self.backend.dress(&chat, &mut shown);
                out.push((chat, shown));
            }
        }
        Ok(out)
    }

    async fn star(&self, chat: &str, message: &str, starred: bool) -> fdo::Result<()> {
        self.backend.star(chat, message, starred).await.map_err(failed)
    }

    /// The starred messages, the newest first: [(chat, message)].
    async fn starred(&self, limit: u32) -> fdo::Result<Vec<(String, Shown)>> {
        let found = self.store.starred(limit.min(500)).map_err(failed)?;
        let mut out = Vec::with_capacity(found.len());
        for (chat, id) in found {
            if let Ok(Some(mut shown)) = self.store.message(&chat, &id) {
                self.backend.dress(&chat, &mut shown);
                out.push((chat, shown));
            }
        }
        Ok(out)
    }

    async fn pin_message(&self, chat: &str, message: &str, seconds: u32) -> fdo::Result<()> {
        self.backend.pin_message(chat, message, seconds).await.map_err(failed)
    }

    async fn pins(&self, chat: &str) -> fdo::Result<Vec<(String, String)>> {
        self.backend.pins(chat).await.map_err(failed)
    }

    async fn send_contact(&self, chat: &str, person: &str) -> fdo::Result<String> {
        self.backend.send_contact(chat, person).await.map_err(failed)
    }

    async fn send_place(&self, chat: &str, latitude: f64, longitude: f64, name: &str, address: &str) -> fdo::Result<String> {
        self.backend.send_place(chat, latitude, longitude, name, address).await.map_err(failed)
    }

    async fn message_info(&self, chat: &str, message: &str) -> fdo::Result<Vec<(String, String, i64, i64, i64)>> {
        self.backend.message_info(chat, message).await.map_err(failed)
    }

    async fn view_status(&self, id: &str) -> fdo::Result<()> {
        self.backend.view_status(id).await.map_err(failed)
    }

    async fn post_status(&self, text: &str, background: u32) -> fdo::Result<String> {
        self.backend.post_status(text, background).await.map_err(failed)
    }

    async fn post_status_file(&self, path: &str, caption: &str) -> fdo::Result<String> {
        self.backend.post_status_file(path, caption).await.map_err(failed)
    }

    async fn delete_status(&self, id: &str) -> fdo::Result<()> {
        self.backend.delete_status(id).await.map_err(failed)
    }

    async fn mute_status(&self, sender: &str, muted: bool) -> fdo::Result<()> {
        self.backend.mute_status(sender, muted).await.map_err(failed)
    }

    async fn muted_statuses(&self) -> fdo::Result<Vec<String>> {
        self.backend.muted_statuses().await.map_err(failed)
    }

    async fn played(&self, chat: &str, message: &str) -> fdo::Result<()> {
        self.backend.played(chat, message).await.map_err(failed)
    }

    async fn chat_info(&self, chat: &str) -> fdo::Result<crate::store::ChatInfo> {
        self.backend.chat_info(chat).await.map_err(failed)
    }

    async fn block(&self, chat: &str, blocked: bool) -> fdo::Result<()> {
        self.backend.block(chat, blocked).await.map_err(failed)
    }

    async fn leave(&self, chat: &str) -> fdo::Result<()> {
        self.backend.leave(chat).await.map_err(failed)
    }

    async fn invite_link(&self, chat: &str, reset: bool) -> fdo::Result<String> {
        self.backend.invite_link(chat, reset).await.map_err(failed)
    }

    async fn set_expiration(&self, chat: &str, seconds: u32) -> fdo::Result<()> {
        self.backend.set_expiration(chat, seconds).await.map_err(failed)
    }

    async fn change_member(&self, chat: &str, member: &str, what: &str) -> fdo::Result<()> {
        self.backend.change_member(chat, member, what).await.map_err(failed)
    }

    async fn describe_group(&self, chat: &str, subject: &str, description: &str) -> fdo::Result<()> {
        self.backend.describe_group(chat, subject, description).await.map_err(failed)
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

    async fn media_asked(&self, chat: &str, message: &str) -> fdo::Result<String> {
        self.backend.media_asked(chat, message).await.map_err(failed)
    }

    async fn stream(&self, chat: &str, message: &str) -> fdo::Result<(String, bool, bool)> {
        self.backend.stream(chat, message).await.map_err(failed)
    }

    async fn more_history(&self, chat: &str) -> fdo::Result<()> {
        self.backend.more_history(chat).await.map_err(failed)
    }

    /// A forum's topics, General first: [(id, title, unread)].
    async fn topics(&self, chat: &str) -> fdo::Result<Vec<(u32, String, u32)>> {
        self.backend.topics(chat).await.map_err(failed)
    }

    async fn viewing_topic(&self, chat: &str, topic: u32) -> fdo::Result<()> {
        self.backend.viewing_topic(chat, topic).await.map_err(failed)
    }

    async fn folders(&self) -> fdo::Result<Vec<(u32, String, u32)>> {
        self.backend.folders().await.map_err(failed)
    }

    async fn list_folder(&self, folder: u32, limit: u32) -> fdo::Result<Vec<Chat>> {
        let mut chats = self.backend.folder_chats(folder).await.map_err(failed)?;
        chats.truncate(limit as usize);
        for chat in &mut chats {
            chat.picture = self.backend.picture(&chat.id);
        }
        Ok(chats)
    }

    async fn logout(&self) -> fdo::Result<()> {
        self.backend.logout().await.map_err(failed)
    }

    async fn password(&self, password: &str) -> fdo::Result<()> {
        self.backend.password(password).await.map_err(failed)
    }
    async fn sign_in(&self, address: &str, password: &str) -> fdo::Result<()> {
        self.backend.sign_in(address, password).await.map_err(failed)
    }
    async fn reply(&self, chat: &str, message: &str, text: &str, everyone: bool, files: Vec<String>) -> fdo::Result<String> {
        self.backend.reply(chat, message, text, everyone, &files).await.map_err(failed)
    }
    async fn attachment(&self, chat: &str, message: &str, index: u32) -> fdo::Result<String> {
        self.backend.attachment(chat, message, index).await.map_err(failed)
    }
    async fn original(&self, chat: &str, message: &str) -> fdo::Result<String> {
        self.backend.original(chat, message).await.map_err(failed)
    }

    async fn camera(&self, on: bool) -> fdo::Result<()> {
        self.backend.camera(on).await.map_err(failed)
    }

    async fn raise_hand(&self, raised: bool) -> fdo::Result<()> {
        self.backend.raise_hand(raised).await.map_err(failed)
    }

    async fn call_react(&self, emoji: &str) -> fdo::Result<()> {
        self.backend.call_react(emoji).await.map_err(failed)
    }

    async fn add_to_call(&self, person: &str) -> fdo::Result<()> {
        self.backend.add_to_call(person).await.map_err(failed)
    }

    async fn share_screen(&self, on: bool) -> fdo::Result<()> {
        self.backend.share_screen(on).await.map_err(failed)
    }

    async fn start_video_call(&self, chat: &str) -> fdo::Result<()> {
        self.backend.start_video_call(chat).await.map_err(failed)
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

    /// Someone in a group call reacted (their name, the emoji): shown a moment over the call.
    #[zbus(signal)]
    async fn call_reaction(emitter: &SignalEmitter<'_>, who: &str, emoji: &str) -> zbus::Result<()>;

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
    /// `service` as the bus name ends: "WhatsApp", "WhatsApp2" for a second account.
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

    pub async fn call_reaction(&self, who: &str, emoji: &str) {
        tell!(self, |inbox| Inbox::call_reaction(inbox.signal_emitter(), who, emoji).await);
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
