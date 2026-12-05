//! The one shape every service has on the session bus, so the shell never learns a
//! protocol: `org.mars.Inbox.<Service>` at `/org/mars/Inbox`, interface `org.mars.Inbox1`.
//!
//!   State        "starting" | "pairing" | "password" | "sign-in" | "connecting" | "connected" | "logged-out"
//!   PairingCode  what to draw as a QR code while pairing; the password's hint while
//!                "password" (the account has two-step verification: `Password(text)`);
//!                the address last used while "sign-in" (a mail account: `SignIn(address, password)`)
//!   Account      who is signed in ("+1 555..."), once known
//!   Unread       chats with something unread, neither muted nor archived
//!   Call         the call there is right now (see `Call`), all empty for none
//!
//!   ListChats(limit, search)  GetChat(id)  ListMessages(chat, before, limit)
//!   Send(chat, text, reply_to) -> id      MarkRead(chat)      Viewing(chat)
//!   SendFile(chat, path, caption) -> id   React(chat, message, emoji)
//!   Media(chat, message) -> file          MoreHistory(chat)   Logout()
//!   Stream(chat, message) -> (file, whole, checked): a video's file as it grows
//!   CancelMedia(chat, message): a Media or Stream fetch under way stops; whoever waits for
//!     it is answered "stopped", and no half file stays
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
//!   Folders() -> [(id, name, count)]   ListFolder(folder, limit): a folder's chats (mail: labels too)
//!   FindChats(query, limit): the service's own search where it has one (Gmail's), else ListChats'
//!   Label(chat, label, on): a mail thread's label (by name) put on or taken off
//!   Draft(chat) -> {message, everyone, to, cc, bcc, subject, text, files}: its unsent answer ({} none)
//!   SaveDraft(chat, message, everyone, to, cc, bcc, subject, text, files) -> chat   DropDraft(chat)
//!   Compose(to, cc, bcc, subject, text, files, chat) -> chat (a new mail's thread; "" not filed yet)
//!   People(query, limit) -> [(name, address)]: whom a new mail may go to
//!   ListReplies(chat, parent, before, limit): a message's replies, oldest first (the message
//!     itself first once the page reaches the first reply)
//!   SendReply(chat, parent, text, in_chat) -> id   SendReplyFile(chat, parent, path, caption, in_chat) -> id
//!   MarkRepliesRead(chat, parent)   Follow(chat, parent, on)   ViewingReplies(chat, parent)
//!   Reactors(chat, message) -> [(emoji, [names])]
//!   Workspaces() -> [(id, name, domain, icon file)] while "sign-in"   ChooseWorkspace(id)
//!   Title, Picture: what the account shows itself as (a workspace's name and icon), "" for the app's
//!   Watch(people): whose availability is on screen ([] once nothing is)
//!   Availability(people) -> {person: availability}: what is known of each now
//!   SetPresence(away)   PauseNotifications(minutes) (0 resumes)   SetStatus(emoji, text, until)
//!   StatusChoices() -> [(emoji, text, when it clears in words, seconds)]   EmojiFile(name) -> file
//!   Me: your own name, picture and availability (`Me`), {} for a service without one
//!   Browse(query, limit) -> [chat]: channels you could join   Join(chat)
//!   CreateChannel(name, private, about) -> chat   HuddleLink(chat) -> address to open it at
//!   ScheduleSend(chat, parent, text, at) -> id (a row of `~scheduled`)   Reschedule(id, at) (at <= now: now)
//!   RecordReply(chat, parent, in_chat): a voice message among replies (StopRecording ends it)
//!
//!   Progress(chat, message, done, total): bytes of a message's media fetched so far
//!     (0, 0: the fetch stopped, it failed); the message comes again once it is whole
//!   Checked(chat, message, upto): bytes from its start checked, so playable (Stream)
//!   Message(chat, message): new, or the same id again when it changed (an edit, its media)
//!   ChatChanged(chat)   Status(chat, message, status)   Deleted(chat, message)
//!   History(chat): older messages arrived (empty: of many chats)
//!   Open(chat): a notification was clicked; the shell shows that chat
//!   OpenReplies(chat, parent): it was a reply's (Open(chat) comes first): the shell shows those replies
//!   Activity(chat, who, what): someone there is "typing", "recording", or stopped ("") (Slack:
//!     in the chat on screen, or among its replies on screen)
//!   Presence(chat, online, last_seen): the person of the chat on screen came or went
//!   Availability(person, availability): someone watched (or a one-to-one chat's person) changed
//!   A reply comes as Message(chat, reply) with `parent` set, its parent again with the new summary.

mod availability;
mod backend;
mod call;
mod draft;
mod inbox;
mod landing;
mod reactions;
mod service;
mod state;

pub use availability::{Availability, Me};
pub use backend::{Backend, Reply};
pub use call::Call;
pub use draft::Draft;
pub use reactions::{reactors_by_emoji, unmarked_emoji};
pub use service::Bus;
pub use state::State;
