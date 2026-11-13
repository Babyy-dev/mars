# mars-inbox

The messaging daemons behind the shell's inbox: one small process per service, each
keeping its own connection, storing its chats, sending its notifications, ringing for
its calls, and offering the same interface on the session bus. The shell (the bar's
count, the peek panel, the Inbox window, the call card: `projects/mars-shell`,
`panels/inbox`) only shows what they report, so it never learns a protocol, and a daemon
works whether or not anything is open. PLAN.md has the why, the measurements and what's
next.

WhatsApp is the service there is. It runs as a linked device, like WhatsApp Web, on
[whatsapp-rust](https://github.com/oxidezap/whatsapp-rust) (pinned to a commit in
Cargo.toml). That is an unofficial client: WhatsApp's terms don't allow one, and an
account can be restricted for using one. Linking is the consent, per person and per
machine; nothing here links by itself.

## Running

```
mars-inbox whatsapp        the WhatsApp daemon (in a terminal it draws the code to scan)
```

Normally it is `mars-inbox@whatsapp.service` (mars/.config/systemd/user), which nothing
enables by default: adding the account in the Inbox window does, and removing it there
signs out and disables it. `setup.sh` runs `install.sh` detached: `make install` (cargo,
release) into `~/.local/bin/mars-inbox`, minutes the first time and nothing when the
source didn't change; daemons that are running move onto the new binary.

A second daemon for the same service takes the bus name and the first steps down, so
starting the unit while one runs by hand is safe.

Exit codes the unit doesn't restart on: 3, signed out (the phone unlinked us, or Remove
in the Inbox window: the session's keys are deleted and the unit disabled); 4, nobody
scanned the code.

## Where things live

```
~/.local/state/mars/inbox/whatsapp/whatsapp.db   the linked session (keys): never copy it between machines
~/.local/state/mars/inbox/whatsapp/inbox.db      chats, messages, names (SQLite)
~/.cache/mars/inbox/whatsapp/pictures/           people's and groups' pictures (a week, then fetched again)
~/.cache/mars/inbox/whatsapp/media/              photos and files you opened, and small photos as they arrive
~/.cache/mars/inbox-target/                      the build tree (~1.7 GB; safe to delete)
```

## The interface: `org.mars.Inbox1`

`org.mars.Inbox.<Service>` at `/org/mars/Inbox`. Chats and messages are dicts (`a{sv}`).

| | |
|---|---|
| properties | `State` (starting, pairing, connecting, connected, logged-out), `PairingCode` (to draw as a QR code), `Account`, `Unread` (chats, not messages), `Call` |
| chats | `ListChats(limit, search)` (pinned first), `GetChat(id)`, `ListArchived(limit)`: id, name, about, group, unread, ts, last, muted, archived, pinned, marked, mentioned (something unread names you or answers you; such a chat counts in `Unread` even muted), picture. A search also finds contacts and groups with no messages yet, and a typed phone number as a chat to start. `name` is WhatsApp's: the name you saved, else the number, else "~ their own name" (`about` holds that beside a number) |
| groups | `Members(chat) -> [(id, name)]`: whom a message can mention. A mention goes in the text as WhatsApp writes it, "@" and the first part of the id; `Send` tags the members it names |
| chat settings | `Pin(chat, pinned)`, `MuteChat(chat, until)` (s; 0 unmutes, -1 for ever), `Archive(chat, archived)`, `MarkUnread(chat)`: sent as WhatsApp chat settings, so the phone follows |
| messages | `ListMessages(chat, before, limit)`: id, sender, name, me, ts, kind, text, quoted, status, media, reactions, edited, mentions and mention_ids (the names its text now holds as "@Asha", where WhatsApp's text had "@" and digits, and whom each means: to set apart and to open), for_you (it names you, or everyone), and for a photo, video or sticker width, height and thumb (the small preview that came with it, as a file); seconds (a video's or voice message's length), size (bytes), gif (a video sent as one: silent, looping), animated (a sticker that moves), poster (a fetched video's first frame), streams (it came with what checks it as it comes, so it can play before it is whole). `MoreHistory(chat)` asks the phone for older ones |
| doing | `Send(chat, text, reply_to) -> id`, `SendFile(chat, path, caption) -> id`, `React(chat, message, emoji)`, `Edit(chat, message, text)`, `Delete(chat, message, for_everyone)`, `Forward(chat, message, to) -> id`, `Typing(chat, what)` ("typing", "recording", ""), `Record(chat)` then `StopRecording(send) -> id` (a voice message), `MarkRead(chat)`, `Viewing(chat)` (on screen: no notification for it; repeat it while it is), `Media(chat, message) -> file` (streamed to disk, told by `Progress`; the message is announced again once it has its file), `Stream(chat, message) -> (file, whole, checked)` (a video to play as it comes: returns at once with where its file grows; `Checked` says how far may be played), `Logout()` |
| calls | `StartCall(chat)`, `Answer()`, `HangUp()` (declines one that rings), `Mute(muted)` |
| signals | `Progress(chat, message, done, total)` (bytes of a fetch so far; 0 of 0: it stopped, failed), `Checked(chat, message, upto)` (bytes from its start checked against the video's sidecar), `Message(chat, message)` (new, or the same id again when it changed), `ChatChanged(chat)`, `Status(chat, message, status)`, `Deleted(chat, message)`, `History(chat)`, `Open(chat)` (a notification was clicked), `Activity(chat, who, what)` (someone is typing or recording, or stopped), `Presence(chat, online, last_seen)` (the person of the chat on screen) |

`busctl --user introspect org.mars.Inbox.WhatsApp /org/mars/Inbox` shows it live.

## Source

```
src/main.rs            the command line; where state and cache live
src/bus.rs             the interface, and Backend: what a service implements
src/store.rs           chats, messages, names on disk; its tests
src/notify.rs          desktop notifications
src/audio.rs           the microphone and speakers as a call wants them; the ring
src/whatsapp/mod.rs    the daemon: session, state, what the shell can ask of it
src/whatsapp/incoming.rs   messages, receipts, history, what other devices changed
src/whatsapp/notes.rs      its notifications: one per chat, their buttons
src/whatsapp/media.rs      pictures, and a message's photo or file
src/whatsapp/calls.rs      voice calls
src/whatsapp/actions.rs    a sent message changed, deleted, sent on
src/whatsapp/presence.rs   who is online or typing, and saying so of us
src/whatsapp/voice.rs      recording a voice message (ffmpeg) and sending it
src/whatsapp/chats.rs      a chat pinned, muted, archived, marked unread; one started by number
src/whatsapp/mentions.rs   a group's members to mention; whom a text names; whether one names you
src/whatsapp/stream.rs     a file checked as it comes (the streaming sidecar), to play before it's whole
```

`make test` runs the unit tests (no account, no network).

## What WhatsApp does here, and doesn't yet

Does: one-to-one and group messages with names from the phone's address book; photos,
stickers and GIFs (small ones fetched as they arrive, others when opened), and voice notes,
videos and documents when opened, streamed to disk with progress (a video's first frame
made into its poster with ffmpeg); a video that came with a streaming sidecar plays as it
comes, each 64 KiB checked before the shell may play it; photos and videos sent go with
their shape, length and a preview (ffprobe, ffmpeg), and without whatsapp-rust's sidecar,
whose windows are laid out unlike WhatsApp's (theirs: each window starts with the 16
bytes before it, the IV for the first; whatsapp-rust's ends with the 16 after it); replies shown with what they answer; edits and deletions; read
state both ways (read here clears the phone, read on the phone clears here); mutes and
archives as set on the phone; delivered and read ticks; sending photos, videos and files; replies and reactions, yours and theirs; older messages fetched from the
phone on scrolling up; voice calls one to one, both ways; changing your own message
(15 minutes), deleting for everyone or for you, forwarding; voice messages recorded and
sent; who is typing, and whether the person of the open chat is online; mentions, read
as names and sent as WhatsApp's, and one that names you or answers you in a group
notifies (and counts) even while the group is muted.

It is online only while a chat is on screen here (WhatsApp tells a device about others
only while it is, and takes the messages' attention from the phone while it is); the
rest of the time the phone keeps getting its own notifications. An account that hides
its own "last seen and online" is shown nobody else's: WhatsApp's rule, not ours.

History: linking asks the phone for a year of every chat (as WhatsApp's desktop program
does). A store made after the link was (this one first was) holds only what came since,
and what `MoreHistory` fetched; unlinking and linking again fills it.

Doesn't yet: stickers as pictures in the list preview; group calls and video
(announced, answered on the phone); status, channels, communities; echo cancelling in
calls; "@all" as a mention of everyone; link previews, polls, starred messages.
