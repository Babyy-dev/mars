//! What a service knows, on disk: its chats, their messages, and people's names. The
//! daemon keeps the connection; history lives here, so nothing has to stay in memory to be
//! shown later.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use zbus::zvariant::{SerializeDict, Type};

/// Who got one of our messages: (id, name, delivered, read, played; s, 0 not yet).
pub type Receipt = (String, String, i64, i64, i64);
/// The oldest message we hold of a chat: (id, from me, time).
pub type Oldest = (String, bool, i64);

/// One chat as the shell lists it.
#[derive(Debug, Clone, Default, PartialEq, SerializeDict, Type)]
#[zvariant(signature = "a{sv}")]
pub struct Chat {
    pub id: String,
    pub name: String,
    pub group: bool,
    pub unread: u32,
    /// Time of the last message (s).
    pub ts: i64,
    /// The last message, as one short line ("You: on my way").
    pub last: String,
    pub muted: bool,
    pub archived: bool,
    /// A file, or empty. The service fills it in.
    pub picture: String,
    /// The name they gave themselves ("~ Alice"), where the title is something else (their
    /// number): what WhatsApp shows beside it. Empty otherwise.
    pub about: String,
    /// Kept at the top of the list.
    pub pinned: bool,
    /// Marked unread by hand (shown as a dot, where there is no count).
    pub marked: bool,
    /// Something unread there names you, or answers you: shown as "@", and counted even
    /// while the chat is muted.
    pub mentioned: bool,
    /// Disappearing messages: they go after this long (s); 0 when they stay.
    pub expiration: u32,
    /// Someone who isn't among your contacts (or a bot), a mail thread outside Primary:
    /// shown, never counted, never "for you".
    pub stranger: bool,
    /// What kind of chat, where the service tells more than person or group: "group",
    /// "channel" (posts), "forum" (topics), "bot", "mail" (a thread); Slack's "channel",
    /// "private", "dm", "group-dm", and the chats listing messages kept elsewhere: "threads"
    /// (`~threads`), "activity" (`~activity`); empty for a person or a plain chat.
    pub kind: String,
    /// You can't write here (a channel of someone else's): the shell shows no field.
    pub readonly: bool,
    /// A mail thread's own labels (the account's, not the system's), by name, sorted.
    pub labels: Vec<String>,
    /// The text of a mail thread's unsent answer, saved as a draft; empty for none.
    pub draft: String,
    /// The one person a one-to-one chat is with, where that isn't the chat's own id (a
    /// Slack DM's user); "" otherwise.
    pub person: String,
    /// A shared channel's or an outside person's company; "" for your own.
    pub org: String,
    /// How many people are in a channel; 0 when not told.
    pub members: u32,
    /// A group that counts (and notifies) every message, not only those naming you: a
    /// Slack chat set to every message, a group DM.
    pub loud: bool,
    /// The availability of a one-to-one chat's `person` (as `bus::Availability` has it):
    /// "active", "away" or ""; notifications paused; in a huddle; their custom status. The
    /// service fills these in.
    pub presence: String,
    pub paused: bool,
    pub huddling: bool,
    pub status_emoji: String,
    pub status_emoji_file: String,
    pub status_text: String,
    pub status_until: i64,
    /// A huddle is going on in the chat.
    pub huddle: bool,
    /// A mail in the thread came with attachments. The service fills it in.
    pub attached: bool,
    /// Replies you follow in this chat that you haven't read (Slack's threads), the newest
    /// one's time (s; 0 for none), it as one line ("Alice: on it"), and the message whose
    /// replies it is among. The service fills these in.
    pub replies_unread: u32,
    pub replies_ts: i64,
    pub replies_line: String,
    pub replies_parent: String,
}

/// What the Inbox shows of a chat when asked (the service fills it in).
#[derive(Debug, Clone, Default, PartialEq, SerializeDict, Type)]
#[zvariant(signature = "a{sv}")]
pub struct ChatInfo {
    pub id: String,
    pub name: String,
    pub group: bool,
    /// A person's "about" line; a group's description.
    pub about: String,
    /// A person's number (+...), where known.
    pub number: String,
    /// Their picture, full size (a file), or empty.
    pub picture: String,
    pub business: bool,
    pub blocked: bool,
    /// Disappearing messages: they go after this long (s); 0 when they stay.
    pub expiration: u32,
    /// A group: when it was made (s) and by whom, its members as (id, name, role: "member",
    /// "admin", "owner"; you are among them as "you ..."; their picture as a file, where
    /// one is kept), whether you are an admin, whether only admins may send, or change its
    /// settings.
    pub created: i64,
    pub creator: String,
    pub members: Vec<(String, String, String, String)>,
    pub admin: bool,
    pub announce: bool,
    pub locked: bool,
}

/// One message as the shell shows it.
#[derive(Debug, Clone, Default, PartialEq, SerializeDict, Type)]
#[zvariant(signature = "a{sv}")]
pub struct Shown {
    pub id: String,
    pub sender: String,
    /// The sender as we know them: address book, else what they call themselves.
    pub name: String,
    pub me: bool,
    pub ts: i64,
    pub kind: String,
    pub text: String,
    /// The message this one answers, as one line, kept with it (it stays when that one is
    /// deleted or isn't here); empty for none.
    pub quoted: String,
    /// That message's id in this chat, so the shell can go to it; empty when it is
    /// elsewhere (a Status) or unknown.
    pub quoted_id: String,
    /// Photos and videos sent together share this (the service's id for the batch); the
    /// shell draws a run of them from one sender as one grid. Empty for none.
    pub album: String,
    pub status: u32,
    /// The picture or file once fetched, else empty.
    pub media: String,
    /// What people answered it with: "👍 2 ❤️", the most first; empty for none.
    pub reactions: String,
    /// Its sender changed it after sending.
    pub edited: bool,
    /// A photo's, a video's, a sticker's size (px) as sent, so its place is the right
    /// shape before it is here; 0 when unknown. The service fills these in.
    pub width: u32,
    pub height: u32,
    /// A small blurry preview that came with it (a file), to show until it is fetched.
    pub thumb: String,
    /// How long a video or a voice message lasts (s), and how big its file is (bytes); 0
    /// when unknown. A video sent as a GIF (silent, looping) is `gif`; a sticker that moves
    /// is `animated`. The service fills these in.
    pub seconds: u32,
    pub size: u64,
    /// A fetched video's first frame, sharp (a file); empty until then.
    pub poster: String,
    /// It can play while it is fetched (it came with what checks it as it comes).
    pub streams: bool,
    pub gif: bool,
    pub animated: bool,
    /// The people its text names, as they now read in it ("@Alice"; "@all" for everyone in
    /// a group), to be set apart; and in the same order, whom each means (a person's or a
    /// group's id; empty for everyone).
    pub mentions: Vec<String>,
    pub mention_ids: Vec<String>,
    /// It names you (or everyone, in a group).
    pub for_you: bool,
    /// You starred it (here or on the phone).
    pub starred: bool,
    /// What it shows besides its text, the service fills these in. A link's preview: its
    /// address, title and description (`thumb` its picture). A place: its name and address
    /// as title and description, `url` where it opens, and where it is. A document: its
    /// file name as title, `mime`, `pages`. A contact: its name as title, and each of the
    /// people it holds as "name\tnumber\twhatsapp id" (the id empty where they have none).
    pub url: String,
    pub title: String,
    pub description: String,
    pub latitude: f64,
    pub longitude: f64,
    pub mime: String,
    pub pages: u32,
    pub people: Vec<String>,
    /// A poll (its question is `title`): its options, how many chose each, which you chose,
    /// and who chose each (names, ", "-joined); how many one may choose (0: any number).
    pub options: Vec<String>,
    pub votes: Vec<u32>,
    pub chosen: Vec<bool>,
    pub voters: Vec<String>,
    pub selectable: u32,
    /// A text Status post's background ("#rrggbb"; empty for none) and its typeface (WhatsApp's
    /// numbering: 0 plain, 1 serif, 2 script, ...).
    pub background: String,
    pub font: u32,
    /// The forum topic it's in (1: General); 0 outside forums.
    pub topic: u32,
    /// A bot's buttons under it, in rows of (label, address): the address only for a button
    /// that opens a link; the others are pressed (`Press`). The service fills these in.
    pub buttons: Vec<Vec<(String, String)>>,
    /// How many have seen it (a channel's post); 0 when not told.
    pub views: u32,
    /// The emoji you answered it with ("" for none): one of `reactions`, yours.
    pub reacted: String,
    /// A mail's HTML, cleaned down to what the shell's rich text draws ("" for a plain
    /// mail); whom it went to and who had a copy ("Name <address>"); its attachments as
    /// (file name, type, bytes), counted from 0 for `Attachment`. The service fills these in.
    pub html: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub attachments: Vec<(String, String, u64)>,
    /// The history a mail quotes, cut from below its own words: as text, and as cleaned
    /// HTML ("" for a plain mail). Both "" when nothing was cut.
    pub quote: String,
    pub quote_html: String,
    /// The message whose replies this one is among ("" for a chat's own message), and
    /// whether it was sent to the chat too.
    pub parent: String,
    pub in_chat: bool,
    /// The replies under it: how many (0: none), who answered as (name, picture file; the
    /// newest first, at most 5), when the last came (s), whether you follow them and how
    /// many of them you haven't read.
    pub replies: u32,
    pub repliers: Vec<(String, String)>,
    pub last_reply: i64,
    pub following: bool,
    pub unread_replies: u32,
    /// A message listed outside its own chat (Threads, Activity): the chat it is in, and
    /// that chat's name. Both "" in its own chat.
    pub origin: String,
    pub origin_name: String,
    /// Every emoji you answered it with, where a service lets you add several (`reacted`
    /// stays the first of them). The service fills it in.
    pub yours: Vec<String>,
    /// Custom emoji it uses, in its text and its reactions: (":name:", picture file).
    pub emoji: Vec<(String, String)>,
    /// Named links: (the words shown in `text`, the address).
    pub links: Vec<(String, String)>,
    /// On an Activity row, what happened: "mention", "reaction", "reply", "invite".
    pub activity: String,
    /// The sender's custom status emoji: a character, or ":name:" (its picture in `emoji`).
    pub sender_emoji: String,
    /// The sender's company, when it isn't yours (Slack Connect); "" otherwise.
    pub org: String,
    /// A scheduled message (listed in `~scheduled`): when it goes (s); 0 otherwise.
    pub scheduled: i64,
    /// An audio or video clip (its `seconds`, `media` as a voice message's), and the words
    /// the service heard in it ("" for none).
    pub clip: bool,
    pub transcript: String,
}

/// What the store keeps of a message's replies: how many, the last one's time (s), who
/// answered (ids, the newest first, at most 5), whether you follow them, how many you
/// haven't read and whether one of those names you, and the service's own mark of how far
/// you read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Replies {
    pub count: u32,
    pub last_ts: i64,
    pub repliers: Vec<String>,
    pub following: bool,
    pub unread: u32,
    pub mentioned: bool,
    pub read_ts: String,
}

/// At most this many repliers are kept per message.
const REPLIERS: usize = 5;

/// How far one of our own messages has got.
/// Where Status posts are kept (theirs and ours): as messages, but in no chat of the list.
pub const STATUS_CHAT: &str = "status@broadcast";

pub mod status {
    #[allow(dead_code)] // what the shell shows before a send returns
    pub const SENDING: u32 = 0;
    pub const SENT: u32 = 1;
    pub const DELIVERED: u32 = 2;
    pub const READ: u32 = 3;
    /// (a receipt, never a message's status: a voice message of ours was played)
    pub const PLAYED: u32 = 4;
    pub const FAILED: u32 = 9;
}

pub struct Message<'a> {
    pub chat: &'a str,
    pub id: &'a str,
    pub sender: &'a str,
    pub sender_name: &'a str,
    pub from_me: bool,
    pub ts: i64,
    /// "text", "image", "video", "voice", "audio", "document", "sticker", "location",
    /// "contact", "poll", "call"; "notice" for a line about the chat (a setting changed),
    /// which never counts as unread.
    pub kind: &'a str,
    pub text: &'a str,
    pub quoted: &'a str,
    pub quoted_id: &'a str,
    pub status: u32,
    /// The service's own encoding of the message, kept for media that can be fetched later.
    pub raw: Option<&'a [u8]>,
}

pub struct Store {
    db: Mutex<Connection>,
    /// Groups count as unread only when they name you (Telegram: big groups and channels
    /// are mostly read in passing). WhatsApp counts every unmuted one.
    quiet_groups: AtomicBool,
}

const VERSION: i32 = 15;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS chats (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL DEFAULT '',  -- a group's subject; a person's name is in people
    is_group    INTEGER NOT NULL DEFAULT 0,
    unread      INTEGER NOT NULL DEFAULT 0,
    last_ts     INTEGER NOT NULL DEFAULT 0,
    last_text   TEXT NOT NULL DEFAULT '',
    muted_until INTEGER NOT NULL DEFAULT 0, -- ms; 0 not muted, -1 until unmuted
    archived    INTEGER NOT NULL DEFAULT 0,
    pinned      INTEGER NOT NULL DEFAULT 0, -- when it was pinned (s); 0 not pinned
    marked      INTEGER NOT NULL DEFAULT 0, -- marked unread by hand
    mentioned   INTEGER NOT NULL DEFAULT 0, -- something unread names you or answers you
    stranger    INTEGER NOT NULL DEFAULT 0, -- not among your contacts, or a bot: never counted
    kind        TEXT NOT NULL DEFAULT '',   -- group, channel, forum, bot (where the service tells)
    readonly    INTEGER NOT NULL DEFAULT 0, -- you can't write here
    expiration  INTEGER NOT NULL DEFAULT 0, -- disappearing messages: they go after this long (s); 0 off
    labels      TEXT NOT NULL DEFAULT '',   -- a mail thread's own labels, one per line
    draft       TEXT NOT NULL DEFAULT '',   -- a mail thread's unsent answer
    person      TEXT NOT NULL DEFAULT '',   -- the one person a one-to-one chat is with, where that isn't its id
    org         TEXT NOT NULL DEFAULT '',   -- a shared chat's or an outside person's company
    members     INTEGER NOT NULL DEFAULT 0, -- how many are in a channel
    loud        INTEGER NOT NULL DEFAULT 0  -- a group that counts every message, even with quiet groups
);
CREATE TABLE IF NOT EXISTS people (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL DEFAULT '',  -- from the address book
    push_name   TEXT NOT NULL DEFAULT '',  -- what they call themselves
    alias_of    TEXT NOT NULL DEFAULT ''   -- the id this person is kept under, when this is their other one
);
CREATE TABLE IF NOT EXISTS messages (
    chat        TEXT NOT NULL,
    id          TEXT NOT NULL,
    sender      TEXT NOT NULL,
    sender_name TEXT NOT NULL,
    from_me     INTEGER NOT NULL,
    ts          INTEGER NOT NULL,
    kind        TEXT NOT NULL,
    text        TEXT NOT NULL,
    quoted      TEXT NOT NULL DEFAULT '',
    quoted_id   TEXT NOT NULL DEFAULT '',
    status      INTEGER NOT NULL DEFAULT 1,
    raw         BLOB,
    media       TEXT NOT NULL DEFAULT '',
    edited      INTEGER NOT NULL DEFAULT 0,
    starred     INTEGER NOT NULL DEFAULT 0,
    parent      TEXT NOT NULL DEFAULT '',   -- the message whose replies this one is among
    in_chat     INTEGER NOT NULL DEFAULT 0, -- a reply sent to the chat too
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS messages_by_time ON messages (chat, ts);
-- each message's replies, as the service tells them
CREATE TABLE IF NOT EXISTS replies (
    chat        TEXT NOT NULL,
    parent      TEXT NOT NULL,
    count       INTEGER NOT NULL DEFAULT 0,
    last_ts     INTEGER NOT NULL DEFAULT 0,  -- the last reply's time (s)
    repliers    TEXT NOT NULL DEFAULT '',    -- ids, the newest first, one per line, at most 5
    following   INTEGER NOT NULL DEFAULT 0,
    unread      INTEGER NOT NULL DEFAULT 0,
    mentioned   INTEGER NOT NULL DEFAULT 0,  -- an unread one names you
    read_ts     TEXT NOT NULL DEFAULT '',    -- the service's mark of how far they were read
    PRIMARY KEY (chat, parent)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS reactions (
    chat        TEXT NOT NULL,
    message     TEXT NOT NULL,
    sender      TEXT NOT NULL,             -- '' for ours
    emoji       TEXT NOT NULL,
    PRIMARY KEY (chat, message, sender)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS pins (
    chat        TEXT NOT NULL,
    message     TEXT NOT NULL,
    until       INTEGER NOT NULL,          -- when the pin runs out (s)
    ts          INTEGER NOT NULL,          -- when it was pinned (s): the latest shows first
    PRIMARY KEY (chat, message)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS votes (
    chat        TEXT NOT NULL,
    poll        TEXT NOT NULL,
    voter       TEXT NOT NULL,             -- '' for ours
    options     TEXT NOT NULL,             -- what they chose: the options' hashes, hex, comma-separated
    ts          INTEGER NOT NULL,          -- when they chose it (ms): an older vote never replaces a newer
    PRIMARY KEY (chat, poll, voter)
) WITHOUT ROWID;
-- who got one of our messages and when: each person's own receipts (message info)
CREATE TABLE IF NOT EXISTS receipts (
    chat        TEXT NOT NULL,
    message     TEXT NOT NULL,
    who         TEXT NOT NULL,
    delivered   INTEGER NOT NULL DEFAULT 0,  -- s, 0 not yet
    read        INTEGER NOT NULL DEFAULT 0,
    played      INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, message, who)
) WITHOUT ROWID;
-- whom mail went to and came from, to suggest as you write an address
CREATE TABLE IF NOT EXISTS addresses (
    address     TEXT PRIMARY KEY,          -- lowercase
    name        TEXT NOT NULL DEFAULT '',
    written     INTEGER NOT NULL DEFAULT 0, -- mails you sent them
    last        INTEGER NOT NULL DEFAULT 0  -- the newest mail to or from them (s)
) WITHOUT ROWID;
-- messages whose file the sender's phone was asked to upload again (unasked: once each)
CREATE TABLE IF NOT EXISTS reasked (
    chat        TEXT NOT NULL,
    message     TEXT NOT NULL,
    PRIMARY KEY (chat, message)
) WITHOUT ROWID;
";

/// One a text mentions (see `Store::with_names`).
struct Named {
    name: String,
    id: String,
    mine: bool,
}

/// From the first store, which kept a person's names on their chat and no status or media.
const FROM_1: &str = "
INSERT OR IGNORE INTO people (id, name, push_name) SELECT id, name, push_name FROM chats WHERE is_group = 0;
UPDATE chats SET name = '' WHERE is_group = 0;
ALTER TABLE chats DROP COLUMN push_name;
ALTER TABLE messages ADD COLUMN quoted TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN status INTEGER NOT NULL DEFAULT 1;
ALTER TABLE messages ADD COLUMN raw BLOB;
ALTER TABLE messages ADD COLUMN media TEXT NOT NULL DEFAULT '';
";

/// A person's names and number, wherever of their two ids they were kept: (saved, their
/// own, the id with their number), as SQL over the id in `who`.
macro_rules! known {
    ($who:literal) => {
        concat!(
            "COALESCE((SELECT k.name FROM people k WHERE (k.id = ", $who, " OR k.alias_of = ", $who, ") AND k.name != ''
                ORDER BY k.id = ", $who, " DESC LIMIT 1), ''),
             COALESCE((SELECT k.push_name FROM people k WHERE (k.id = ", $who, " OR k.alias_of = ", $who, ") AND k.push_name != ''
                ORDER BY k.id = ", $who, " DESC LIMIT 1), ''),
             CASE WHEN ", $who, " LIKE '%@s.whatsapp.net' THEN ", $who, " ELSE COALESCE((SELECT k.id FROM people k
                WHERE k.alias_of = ", $who, " AND k.id LIKE '%@s.whatsapp.net' LIMIT 1), '') END"
        )
    };
}

// id, a group's subject, (saved, their own, number), ..., and what to sort a search by
const CHAT: &str = concat!(
    "SELECT c.id, c.name, ",
    known!("c.id"),
    ", c.is_group, c.unread, c.last_ts, c.last_text, (c.muted_until < 0 OR c.muted_until > ?1), c.archived,
        COALESCE(NULLIF(c.name, ''), NULLIF(p.name, ''), NULLIF(p.push_name, ''), c.id), c.pinned > 0, c.marked, c.mentioned, c.expiration, c.stranger, c.kind, c.readonly,
        c.labels, c.draft, c.person, c.org, c.members, c.loud
     FROM chats c LEFT JOIN people p ON p.id = c.id"
);

/// What to call someone, as WhatsApp does. As a chat's title: the name you saved for them,
/// else their number, else the name they gave themselves, marked as theirs ("~ Alice").
/// As a group's member (`member`), their own name comes before their number. Yourself:
/// your name and "(You)".
pub fn title(saved: &str, own: &str, number: &str, id: &str, member: bool, me: bool) -> String {
    let theirs = (!own.trim().is_empty()).then(|| format!("~\u{202f}{}", own.trim()));
    let number = (!number.is_empty()).then(|| phone(number));
    let saved = (!saved.trim().is_empty()).then(|| saved.trim().to_string());
    if me {
        let name = saved.or_else(|| (!own.trim().is_empty()).then(|| own.trim().to_string()));
        return name.map_or_else(|| "You".to_string(), |name| format!("{name} (You)"));
    }
    let found = if member { saved.or(theirs).or(number) } else { saved.or(number).or(theirs) };
    found.unwrap_or_else(|| fallback_name(id))
}

/// A number as it is read out: "+91 98765 43210". Only India's is spaced (the rest of the
/// world's lengths vary by country); any other stays "+" and its digits.
pub fn phone(id: &str) -> String {
    let digits = id.split(['@', ':', '.']).next().unwrap_or(id);
    match digits.strip_prefix("91") {
        Some(rest) if rest.len() == 10 && rest.bytes().all(|b| b.is_ascii_digit()) => {
            format!("+91 {} {}", &rest[..5], &rest[5..])
        }
        _ => format!("+{digits}"),
    }
}

/// A chat's last line is one line, and short: a forwarded essay must not ride along in
/// every list.
const PREVIEW_CHARS: usize = 140;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// A media message's text: what it is, then its caption after ": " when it has one.
pub fn labelled(label: &str, caption: &str) -> String {
    if caption.trim().is_empty() { label.to_string() } else { format!("{label}: {caption}") }
}

/// `text` as one short line.
pub fn preview(text: &str) -> String {
    let mut line = String::with_capacity(PREVIEW_CHARS + 4);
    let mut count = 0;
    for word in text.split_whitespace() {
        if count > 0 {
            line.push(' ');
            count += 1;
        }
        for c in word.chars() {
            if count >= PREVIEW_CHARS {
                line.push('…');
                return line;
            }
            line.push(c);
            count += 1;
        }
    }
    line
}

/// What stands for a chat we have no name for: the number, or the id's first part.
/// Bytes as lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn fallback_name(id: &str) -> String {
    match id.split_once('@') {
        Some((user, "s.whatsapp.net")) => phone(user),
        Some((user, _)) => user.to_string(),
        None => id.to_string(),
    }
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        Self::prepare(db)
    }

    #[cfg(test)]
    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> Result<Self> {
        let version: i32 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let has_chats: bool =
            db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'chats'", [], |row| row.get(0))?;
        db.execute_batch(SCHEMA)?;
        if has_chats && version < 2 {
            db.execute_batch(FROM_1)?;
        }
        if has_chats && version < 3 {
            // (a store carried over from the first version has just made `people`, whole)
            let has_alias: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('people') WHERE name = 'alias_of'",
                [],
                |row| row.get(0),
            )?;
            if !has_alias {
                db.execute_batch("ALTER TABLE people ADD COLUMN alias_of TEXT NOT NULL DEFAULT ''")?;
            }
            // Which of a person's two ids is the other's alias comes with the contacts: ask again.
            db.execute_batch(
                "DELETE FROM meta WHERE key = 'synced';
                 DELETE FROM people WHERE id LIKE '%@newsletter';
                 UPDATE messages SET sender = substr(sender, 1, instr(sender, ':') - 1) || substr(sender, instr(sender, '@'))
                    WHERE instr(sender, ':') > 0 AND instr(sender, ':') < instr(sender, '@');",
            )?;
        }
        if has_chats && version < 4 {
            let has_edited: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('messages') WHERE name = 'edited'",
                [],
                |row| row.get(0),
            )?;
            if !has_edited {
                db.execute_batch("ALTER TABLE messages ADD COLUMN edited INTEGER NOT NULL DEFAULT 0")?;
            }
        }
        if has_chats && version < 5 {
            for (column, sql) in [
                ("pinned", "ALTER TABLE chats ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0"),
                ("marked", "ALTER TABLE chats ADD COLUMN marked INTEGER NOT NULL DEFAULT 0"),
            ] {
                let has: bool = db.query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('chats') WHERE name = ?1",
                    params![column],
                    |row| row.get(0),
                )?;
                if !has {
                    db.execute_batch(sql)?;
                }
            }
            // Pins come with the chat settings: ask for them again.
            db.execute_batch("DELETE FROM meta WHERE key = 'synced'")?;
        }
        if has_chats && version < 6 {
            let has: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('chats') WHERE name = 'mentioned'",
                [],
                |row| row.get(0),
            )?;
            if !has {
                db.execute_batch("ALTER TABLE chats ADD COLUMN mentioned INTEGER NOT NULL DEFAULT 0")?;
            }
        }
        if has_chats && version < 7 {
            let has: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('chats') WHERE name = 'expiration'",
                [],
                |row| row.get(0),
            )?;
            if !has {
                db.execute_batch("ALTER TABLE chats ADD COLUMN expiration INTEGER NOT NULL DEFAULT 0")?;
            }
        }
        if has_chats && version < 8 {
            let has: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('messages') WHERE name = 'starred'",
                [],
                |row| row.get(0),
            )?;
            if !has {
                db.execute_batch("ALTER TABLE messages ADD COLUMN starred INTEGER NOT NULL DEFAULT 0")?;
            }
        }
        if has_chats && version < 10 {
            // Contacts past the event queue's first 256 were lost: ask for them again.
            db.execute_batch("DELETE FROM meta WHERE key = 'synced'")?;
        }
        if has_chats && version < 11 {
            let has: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('chats') WHERE name = 'stranger'",
                [],
                |row| row.get(0),
            )?;
            if !has {
                db.execute_batch("ALTER TABLE chats ADD COLUMN stranger INTEGER NOT NULL DEFAULT 0")?;
            }
        }
        if has_chats && version < 12 {
            let has: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('chats') WHERE name = 'kind'",
                [],
                |row| row.get(0),
            )?;
            if !has {
                db.execute_batch(
                    "ALTER TABLE chats ADD COLUMN kind TEXT NOT NULL DEFAULT '';
                     ALTER TABLE chats ADD COLUMN readonly INTEGER NOT NULL DEFAULT 0",
                )?;
            }
        }
        if has_chats && version < 13 {
            let has: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('chats') WHERE name = 'labels'",
                [],
                |row| row.get(0),
            )?;
            if !has {
                db.execute_batch(
                    "ALTER TABLE chats ADD COLUMN labels TEXT NOT NULL DEFAULT '';
                     ALTER TABLE chats ADD COLUMN draft TEXT NOT NULL DEFAULT ''",
                )?;
            }
        }
        if has_chats && version < 14 {
            for (table, column, sql) in [
                ("chats", "person", "ALTER TABLE chats ADD COLUMN person TEXT NOT NULL DEFAULT ''"),
                ("chats", "org", "ALTER TABLE chats ADD COLUMN org TEXT NOT NULL DEFAULT ''"),
                ("chats", "members", "ALTER TABLE chats ADD COLUMN members INTEGER NOT NULL DEFAULT 0"),
                ("chats", "loud", "ALTER TABLE chats ADD COLUMN loud INTEGER NOT NULL DEFAULT 0"),
                ("messages", "parent", "ALTER TABLE messages ADD COLUMN parent TEXT NOT NULL DEFAULT ''"),
                ("messages", "in_chat", "ALTER TABLE messages ADD COLUMN in_chat INTEGER NOT NULL DEFAULT 0"),
            ] {
                let has: bool = db.query_row(
                    "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
                    params![table, column],
                    |row| row.get(0),
                )?;
                if !has {
                    db.execute_batch(sql)?;
                }
            }
        }
        if has_chats && version < 15 {
            let has: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('messages') WHERE name = 'quoted_id'",
                [],
                |row| row.get(0),
            )?;
            if !has {
                db.execute_batch("ALTER TABLE messages ADD COLUMN quoted_id TEXT NOT NULL DEFAULT ''")?;
            }
        }
        db.execute_batch("CREATE INDEX IF NOT EXISTS messages_by_parent ON messages (chat, parent, ts)")?;
        if version != VERSION {
            db.pragma_update(None, "user_version", VERSION)?;
        }
        Ok(Self { db: Mutex::new(db), quiet_groups: AtomicBool::new(false) })
    }

    fn chat_exists(db: &Connection, chat: &str, is_group: bool) -> rusqlite::Result<()> {
        db.execute(
            "INSERT INTO chats (id, is_group) VALUES (?1, ?2) ON CONFLICT (id) DO NOTHING",
            params![chat, is_group],
        )?;
        Ok(())
    }

    /// The chat's last line for this message: who said it, where that isn't plain.
    fn last_line(db: &Connection, m: &Message, is_group: bool) -> String {
        let text = preview(m.text);
        if m.kind == "notice" {
            return text;  // (it says who already: "You pinned a message")
        }
        if m.from_me {
            return format!("You: {text}");
        }
        if !is_group {
            return text;
        }
        let known: Option<String> = db
            .query_row(
                "SELECT COALESCE(NULLIF(name, ''), NULLIF(push_name, '')) FROM people WHERE id = ?1",
                params![m.sender],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten();
        let who = known.as_deref().unwrap_or(m.sender_name);
        match who.split_whitespace().next() {
            Some(first) => format!("{first}: {text}"),
            None => text,
        }
    }

    /// Adds a message; `live` ones also count as unread. Returns false when we already had it.
    pub fn add_message(&self, m: &Message, is_group: bool, live: bool) -> Result<bool> {
        let db = self.db.lock().unwrap();
        Self::chat_exists(&db, m.chat, is_group)?;
        let added = db.execute(
            "INSERT INTO messages (chat, id, sender, sender_name, from_me, ts, kind, text, quoted, quoted_id, status, raw)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) ON CONFLICT DO NOTHING",
            params![m.chat, m.id, m.sender, m.sender_name, m.from_me, m.ts, m.kind, m.text, m.quoted, m.quoted_id, m.status, m.raw],
        )? > 0;
        if !added {
            return Ok(false);
        }
        if !m.from_me && !m.sender_name.is_empty() && !m.sender.is_empty() {
            db.execute(
                "INSERT INTO people (id, push_name) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET push_name = excluded.push_name",
                params![m.sender, m.sender_name],
            )?;
        }
        if m.chat == STATUS_CHAT {
            return Ok(true); // (a Status post: no chat's last line, nothing unread)
        }
        let line = Self::last_line(&db, m, is_group);
        db.execute(
            "UPDATE chats SET last_ts = ?2, last_text = ?3 WHERE id = ?1 AND last_ts <= ?2",
            params![m.chat, m.ts, line],
        )?;
        if live && m.kind != "notice" {
            // Our own message from any device means the chat has been looked at.
            let unread = if m.from_me { "0" } else { "unread + 1" };
            db.execute(&format!("UPDATE chats SET unread = {unread} WHERE id = ?1"), params![m.chat])?;
        }
        Ok(true)
    }

    /// Moves one of our messages along (sent, delivered, read); never back. True if it moved.
    pub fn set_status(&self, chat: &str, id: &str, status: u32) -> Result<bool> {
        let db = self.db.lock().unwrap();
        let moved = db.execute(
            "UPDATE messages SET status = ?3 WHERE chat = ?1 AND id = ?2 AND from_me = 1
             AND (status < ?3 OR status = 9 OR (?3 = 9 AND status = 0))",
            params![chat, id, status],
        )?;
        Ok(moved > 0)
    }

    /// `sender` ('' for us) answered a message with `emoji`, or took that back (empty).
    /// True if the message is one we hold.
    pub fn set_reaction(&self, chat: &str, message: &str, sender: &str, emoji: &str) -> Result<bool> {
        let db = self.db.lock().unwrap();
        if emoji.is_empty() {
            db.execute(
                "DELETE FROM reactions WHERE chat = ?1 AND message = ?2 AND sender = ?3",
                params![chat, message, sender],
            )?;
        } else {
            db.execute(
                "INSERT INTO reactions (chat, message, sender, emoji) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (chat, message, sender) DO UPDATE SET emoji = excluded.emoji",
                params![chat, message, sender, emoji],
            )?;
        }
        Ok(db.query_row("SELECT COUNT(*) FROM messages WHERE chat = ?1 AND id = ?2", params![chat, message], |row| {
            row.get(0)
        })?)
    }

    /// The emoji we answered a message with, if we did (our row: sender '').
    pub fn own_reaction(&self, chat: &str, message: &str) -> Option<String> {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT emoji FROM reactions WHERE chat = ?1 AND message = ?2 AND sender = ''",
            params![chat, message],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten()
    }

    /// A message's reactions as (sender, emoji), ours first: for a service that keeps who
    /// sent each.
    pub fn reactions_by(&self, chat: &str, message: &str) -> Result<Vec<(String, String)>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare(
            "SELECT sender, emoji FROM reactions WHERE chat = ?1 AND message = ?2 ORDER BY sender <> '', sender",
        )?;
        let rows = query.query_map(params![chat, message], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// All of a message's reactions at once, as (sender, emoji), for a service that tells
    /// them as a whole (Telegram: counts, and who only in small chats). True if we have it.
    pub fn set_reactions(&self, chat: &str, message: &str, reactions: &[(String, String)]) -> Result<bool> {
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM reactions WHERE chat = ?1 AND message = ?2", params![chat, message])?;
        for (sender, emoji) in reactions {
            tx.execute(
                "INSERT OR REPLACE INTO reactions (chat, message, sender, emoji) VALUES (?1, ?2, ?3, ?4)",
                params![chat, message, sender, emoji],
            )?;
        }
        let have: bool =
            tx.query_row("SELECT COUNT(*) FROM messages WHERE chat = ?1 AND id = ?2", params![chat, message], |row| row.get(0))?;
        tx.commit()?;
        Ok(have)
    }

    /// The chats holding a message by this id, but those whose id starts with `except`:
    /// for a service whose deletions name only the message (Telegram, outside channels).
    pub fn chats_with(&self, message: &str, except: &str) -> Result<Vec<String>> {
        let db = self.db.lock().unwrap();
        let mut query =
            db.prepare_cached("SELECT chat FROM messages WHERE id = ?1 AND (?2 = '' OR substr(chat, 1, length(?2)) != ?2)")?;
        let rows = query.query_map(params![message, except], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Messages whose text has `query` in it (any case), the newest first: (chat, message).
    /// `chat` empty: in every chat.
    pub fn search(&self, chat: &str, query: &str, limit: u32) -> Result<Vec<(String, String)>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let db = self.db.lock().unwrap();
        let pattern = format!("%{}%", query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut q = db.prepare_cached(
            "SELECT chat, id FROM messages WHERE (?1 = '' OR chat = ?1) AND kind NOT IN ('notice', 'deleted')
             AND text LIKE ?2 ESCAPE '\\' ORDER BY ts DESC LIMIT ?3",
        )?;
        let rows = q.query_map(params![chat, pattern, limit], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A message starred, or not any more. True if we have it.
    pub fn set_starred(&self, chat: &str, id: &str, starred: bool) -> Result<bool> {
        let db = self.db.lock().unwrap();
        Ok(db.execute("UPDATE messages SET starred = ?3 WHERE chat = ?1 AND id = ?2", params![chat, id, starred])? > 0)
    }

    /// The starred messages, the newest first: (chat, id).
    pub fn starred(&self, limit: u32) -> Result<Vec<(String, String)>> {
        let db = self.db.lock().unwrap();
        let mut q = db.prepare_cached("SELECT chat, id FROM messages WHERE starred = 1 ORDER BY ts DESC LIMIT ?1")?;
        let rows = q.query_map(params![limit], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A message pinned in its chat until `until` (s), or (until 0) no longer.
    pub fn set_pin(&self, chat: &str, message: &str, until: i64, ts: i64) -> Result<()> {
        let db = self.db.lock().unwrap();
        if until <= 0 {
            db.execute("DELETE FROM pins WHERE chat = ?1 AND message = ?2", params![chat, message])?;
        } else {
            db.execute(
                "INSERT INTO pins (chat, message, until, ts) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (chat, message) DO UPDATE SET until = excluded.until, ts = excluded.ts",
                params![chat, message, until, ts],
            )?;
        }
        Ok(())
    }

    /// The messages pinned in a chat now, the latest pinned first: (id, its line).
    pub fn pins(&self, chat: &str) -> Result<Vec<(String, String)>> {
        let db = self.db.lock().unwrap();
        let now = now_ms() / 1000;
        let mut query = db.prepare_cached(
            "SELECT p.message, COALESCE(m.text, '') FROM pins p LEFT JOIN messages m ON m.chat = p.chat AND m.id = p.message
             WHERE p.chat = ?1 AND p.until > ?2 ORDER BY p.ts DESC",
        )?;
        let me = Self::me(&db);
        let group = chat.ends_with("@g.us");
        let rows = query.query_map(params![chat, now], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
        let rows: Vec<(String, String)> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(rows.into_iter().map(|(id, text)| (id, preview(&Self::with_names(&db, &text, &me, group).0))).collect())
    }

    /// Someone's choice in a poll (`voter` '' for ours; `options` the chosen options' hashes,
    /// none: they took their vote back), unless a later one of theirs is kept already. True
    /// if we have the poll.
    pub fn set_vote(&self, chat: &str, poll: &str, voter: &str, options: &[Vec<u8>], ts: i64) -> Result<bool> {
        let db = self.db.lock().unwrap();
        let options: Vec<String> = options.iter().map(|hash| hex(hash)).collect();
        db.execute(
            "INSERT INTO votes (chat, poll, voter, options, ts) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (chat, poll, voter) DO UPDATE SET options = excluded.options, ts = excluded.ts
             WHERE excluded.ts >= votes.ts",
            params![chat, poll, voter, options.join(","), ts],
        )?;
        Ok(db.query_row("SELECT COUNT(*) FROM messages WHERE chat = ?1 AND id = ?2", params![chat, poll], |row| {
            row.get(0)
        })?)
    }

    /// `who` got one of our messages (status::DELIVERED), read it (READ) or played it
    /// (PLAYED) at `ts` (s). Reading is getting it too; the first time of each is kept.
    pub fn add_receipt(&self, chat: &str, message: &str, who: &str, what: u32, ts: i64) -> Result<()> {
        let (delivered, read, played) = match what {
            status::PLAYED => (ts, ts, ts),
            status::READ => (ts, ts, 0),
            _ => (ts, 0, 0),
        };
        let db = self.db.lock().unwrap();
        db.execute(
            "INSERT INTO receipts (chat, message, who, delivered, read, played) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (chat, message, who) DO UPDATE SET
                delivered = CASE WHEN receipts.delivered = 0 THEN excluded.delivered ELSE receipts.delivered END,
                read = CASE WHEN receipts.read = 0 THEN excluded.read ELSE receipts.read END,
                played = CASE WHEN receipts.played = 0 THEN excluded.played ELSE receipts.played END",
            params![chat, message, who, delivered, read, played],
        )?;
        Ok(())
    }

    /// Who got one of our messages: (id, name, delivered, read, played; s, 0 not yet), the
    /// latest readers first.
    pub fn receipts(&self, chat: &str, message: &str) -> Result<Vec<Receipt>> {
        let db = self.db.lock().unwrap();
        let sql = concat!(
            "SELECT r.who, r.delivered, r.read, r.played, ", known!("r.who"),
            " FROM receipts r WHERE r.chat = ?1 AND r.message = ?2 ORDER BY r.read DESC, r.delivered DESC"
        );
        let mut query = db.prepare_cached(sql)?;
        let rows = query.query_map(params![chat, message], |row| {
            let who: String = row.get(0)?;
            let (saved, own, number): (String, String, String) = (row.get(4)?, row.get(5)?, row.get(6)?);
            Ok((who.clone(), title(&saved, &own, &number, &who, true, false), row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many have read one of our messages.
    pub fn readers(&self, chat: &str, message: &str) -> Result<usize> {
        let db = self.db.lock().unwrap();
        let n: i64 = db.query_row(
            "SELECT COUNT(*) FROM receipts WHERE chat = ?1 AND message = ?2 AND read > 0",
            params![chat, message],
            |row| row.get(0),
        )?;
        Ok(n as usize)
    }

    /// Each vote in a poll: (voter, '' for ours; the voter's name; the chosen options' hashes, hex).
    pub fn votes(&self, chat: &str, poll: &str) -> Result<Vec<(String, String, Vec<String>)>> {
        let db = self.db.lock().unwrap();
        let sql = concat!("SELECT v.voter, v.options, ", known!("v.voter"), " FROM votes v WHERE v.chat = ?1 AND v.poll = ?2");
        let mut query = db.prepare_cached(sql)?;
        let rows = query.query_map(params![chat, poll], |row| {
            let (voter, options): (String, String) = (row.get(0)?, row.get(1)?);
            let (saved, own, number): (String, String, String) = (row.get(2)?, row.get(3)?, row.get(4)?);
            let name = if voter.is_empty() { "You".to_string() } else { title(&saved, &own, &number, &voter, true, false) };
            let options = options.split(',').filter(|o| !o.is_empty()).map(str::to_string).collect();
            Ok((voter, name, options))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The message was changed by its sender. True if we had it.
    pub fn edit_message(&self, chat: &str, id: &str, text: &str) -> Result<bool> {
        let db = self.db.lock().unwrap();
        let was: Option<(String, i64)> = db
            .query_row("SELECT text, ts FROM messages WHERE chat = ?1 AND id = ?2", params![chat, id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        let Some((was, ts)) = was else { return Ok(false) };
        db.execute("UPDATE messages SET text = ?3, edited = 1 WHERE chat = ?1 AND id = ?2", params![chat, id, text])?;
        // The chat's last line follows when this is the message it shows.
        db.execute(
            "UPDATE chats SET last_text = substr(last_text, 1, length(last_text) - length(?3)) || ?4
             WHERE id = ?1 AND last_ts = ?2 AND substr(last_text, -length(?3)) = ?3",
            params![chat, ts, preview(&was), preview(text)],
        )?;
        Ok(true)
    }

    /// The message was deleted for everyone: it stays where it was, as a line saying so
    /// (kind "deleted"), without what it held. True if we had it and it wasn't one already.
    pub fn revoke_message(&self, chat: &str, id: &str) -> Result<bool> {
        let db = self.db.lock().unwrap();
        let gone = db.execute(
            "UPDATE messages SET kind = 'deleted', quoted = '', quoted_id = '', raw = NULL, media = '', edited = 0,
                text = CASE WHEN from_me THEN 'You deleted this message' ELSE 'This message was deleted' END
             WHERE chat = ?1 AND id = ?2 AND kind != 'deleted'",
            params![chat, id],
        )? > 0;
        db.execute("DELETE FROM reactions WHERE chat = ?1 AND message = ?2", params![chat, id])?;
        if gone {
            db.execute(
                "UPDATE chats SET last_text = 'Message deleted' WHERE id = ?1
                 AND last_ts = (SELECT ts FROM messages WHERE chat = ?1 AND id = ?2)
                 AND last_ts >= COALESCE((SELECT MAX(ts) FROM messages WHERE chat = ?1), 0)",
                params![chat, id],
            )?;
        }
        Ok(gone)
    }

    /// Someone's Status post was seen (here, or on the phone). True if it wasn't before.
    pub fn set_seen(&self, chat: &str, id: &str) -> Result<bool> {
        let db = self.db.lock().unwrap();
        Ok(db.execute(
            "UPDATE messages SET status = ?3 WHERE chat = ?1 AND id = ?2 AND from_me = 0 AND status < ?3",
            params![chat, id, status::READ],
        )? > 0)
    }

    /// Messages of `chat` from before `ts` (s) gone, with their receipts; the files they
    /// had fetched, to delete.
    pub fn forget_before(&self, chat: &str, ts: i64) -> Result<Vec<String>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare("SELECT media FROM messages WHERE chat = ?1 AND ts < ?2 AND media != ''")?;
        let files = query.query_map(params![chat, ts], |row| row.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        db.execute(
            "DELETE FROM receipts WHERE chat = ?1 AND message IN (SELECT id FROM messages WHERE chat = ?1 AND ts < ?2)",
            params![chat, ts],
        )?;
        db.execute("DELETE FROM messages WHERE chat = ?1 AND ts < ?2", params![chat, ts])?;
        Ok(files)
    }

    /// The people in the address book (each once: under the id they're kept by).
    pub fn contacts(&self) -> Result<Vec<String>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare(
            "SELECT id FROM people WHERE name != '' AND alias_of = '' AND id NOT LIKE '%@g.us' AND id NOT LIKE '%@broadcast'",
        )?;
        let rows = query.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The other id a person is known by (their number's where this is their hidden one, and
    /// the other way), if we know it.
    pub fn other_id(&self, id: &str) -> Option<String> {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT id FROM people WHERE alias_of = ?1 UNION SELECT alias_of FROM people WHERE id = ?1 AND alias_of != '' LIMIT 1",
            params![id],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten()
    }

    /// The message was deleted from our own devices: gone altogether. True if we had it.
    /// The chat's last line follows when it was the last.
    pub fn delete_message(&self, chat: &str, id: &str) -> Result<bool> {
        let db = self.db.lock().unwrap();
        let gone = db.execute("DELETE FROM messages WHERE chat = ?1 AND id = ?2", params![chat, id])? > 0;
        db.execute("DELETE FROM reactions WHERE chat = ?1 AND message = ?2", params![chat, id])?;
        db.execute("DELETE FROM reasked WHERE chat = ?1 AND message = ?2", params![chat, id])?;
        if gone {
            db.execute(
                "UPDATE chats SET last_text = 'Message deleted' WHERE id = ?1
                 AND last_ts > COALESCE((SELECT MAX(ts) FROM messages WHERE chat = ?1), 0)",
                params![chat],
            )?;
        }
        Ok(gone)
    }

    /// What the service kept of a message, for fetching its media, and the file if it's here already.
    pub fn raw(&self, chat: &str, id: &str) -> Result<Option<(Option<Vec<u8>>, String)>> {
        let db = self.db.lock().unwrap();
        Ok(db
            .query_row("SELECT raw, media FROM messages WHERE chat = ?1 AND id = ?2", params![chat, id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?)
    }

    /// Messages with something to fetch that hasn't been, as (chat, id, what was kept).
    pub fn unfetched(&self) -> Result<Vec<(String, String, Vec<u8>)>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare("SELECT chat, id, raw FROM messages WHERE raw IS NOT NULL AND media = ''")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The message turned out to be of another kind: nothing is kept of it to fetch.
    pub fn retitle(&self, chat: &str, id: &str, kind: &str, text: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute(
            "UPDATE messages SET kind = ?3, text = ?4, raw = NULL WHERE chat = ?1 AND id = ?2",
            params![chat, id, kind, text],
        )?;
        Ok(())
    }

    /// Replaces what the service kept of a message (it was changed).
    pub fn set_raw(&self, chat: &str, id: &str, raw: &[u8]) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE messages SET raw = ?3 WHERE chat = ?1 AND id = ?2", params![chat, id, raw])?;
        Ok(())
    }

    /// Notes that the sender's phone is asked to upload a message's file again: true the
    /// first time, false if it was asked before.
    pub fn reask(&self, chat: &str, id: &str) -> Result<bool> {
        let db = self.db.lock().unwrap();
        let first = db.execute("INSERT OR IGNORE INTO reasked (chat, message) VALUES (?1, ?2)", params![chat, id])?;
        Ok(first > 0)
    }

    pub fn set_media(&self, chat: &str, id: &str, path: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE messages SET media = ?3 WHERE chat = ?1 AND id = ?2", params![chat, id, path])?;
        Ok(())
    }

    /// What the service says about a chat. `None` leaves a field as it is.
    #[allow(clippy::too_many_arguments)]
    pub fn describe_chat(
        &self,
        chat: &str,
        is_group: bool,
        name: Option<&str>,
        unread: Option<u32>,
        muted_until: Option<i64>,
        archived: Option<bool>,
    ) -> Result<()> {
        let db = self.db.lock().unwrap();
        Self::chat_exists(&db, chat, is_group)?;
        // Only a group's name lives on the chat.
        let name = if is_group { name } else { None };
        db.execute(
            "UPDATE chats SET
                name = COALESCE(NULLIF(?2, ''), name),
                unread = COALESCE(?3, unread),
                muted_until = COALESCE(?4, muted_until),
                archived = COALESCE(?5, archived)
             WHERE id = ?1",
            params![chat, name, unread, muted_until, archived],
        )?;
        Ok(())
    }

    /// Pinned (when, s) or not (0).
    pub fn set_pinned(&self, chat: &str, is_group: bool, since: i64) -> Result<()> {
        let db = self.db.lock().unwrap();
        Self::chat_exists(&db, chat, is_group)?;
        db.execute("UPDATE chats SET pinned = ?2 WHERE id = ?1", params![chat, since.max(0)])?;
        Ok(())
    }

    /// Marked unread by hand, or not.
    pub fn set_marked(&self, chat: &str, is_group: bool, marked: bool) -> Result<()> {
        let db = self.db.lock().unwrap();
        Self::chat_exists(&db, chat, is_group)?;
        db.execute("UPDATE chats SET marked = ?2 WHERE id = ?1", params![chat, marked])?;
        Ok(())
    }

    /// Someone not among your contacts, or a bot (or no longer): never counted unread.
    /// Only a chat there is already (a group's members aren't made chats by it).
    pub fn set_stranger(&self, chat: &str, stranger: bool) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE chats SET stranger = ?2 WHERE id = ?1", params![chat, stranger])?;
        Ok(())
    }

    /// What kind of chat it is: "channel", "forum", ... (set_kind), or empty.
    pub fn kind(&self, chat: &str) -> String {
        let db = self.db.lock().unwrap();
        db.query_row("SELECT kind FROM chats WHERE id = ?1", params![chat], |row| row.get(0)).unwrap_or_default()
    }

    /// What kind of chat it is ("channel", "forum", ...), and whether you can write in it.
    pub fn set_kind(&self, chat: &str, kind: &str, readonly: bool) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE chats SET kind = ?2, readonly = ?3 WHERE id = ?1", params![chat, kind, readonly])?;
        Ok(())
    }

    /// A mail thread's own labels, by name.
    pub fn set_labels(&self, chat: &str, labels: &[String]) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE chats SET labels = ?2 WHERE id = ?1", params![chat, labels.join("\n")])?;
        Ok(())
    }

    /// The text of a thread's unsent answer (empty: none); the chat is made if it isn't one yet.
    pub fn set_draft(&self, chat: &str, is_group: bool, draft: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        Self::chat_exists(&db, chat, is_group)?;
        db.execute("UPDATE chats SET draft = ?2 WHERE id = ?1", params![chat, draft])?;
        Ok(())
    }

    /// A chat's time and last line, for one with no messages to take them from (a mail
    /// that is only a draft so far).
    pub fn set_last(&self, chat: &str, ts: i64, line: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE chats SET last_ts = ?2, last_text = ?3 WHERE id = ?1", params![chat, ts, preview(line)])?;
        Ok(())
    }

    /// A chat's time and last line taken again from its newest message (one whose last line
    /// came from elsewhere: a draft's, before its thread's mails were here).
    pub fn refresh_last(&self, chat: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        Self::last_from_newest(&db, chat)
    }

    fn last_from_newest(db: &Connection, chat: &str) -> Result<()> {
        let newest: Option<(String, String, String, bool, i64, String, String)> = db
            .query_row(
                "SELECT id, sender, sender_name, from_me, ts, kind, text FROM messages WHERE chat = ?1
                 ORDER BY ts DESC, id DESC LIMIT 1",
                params![chat],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
            )
            .optional()?;
        let Some((id, sender, sender_name, from_me, ts, kind, text)) = newest else { return Ok(()) };
        let is_group: bool =
            db.query_row("SELECT is_group FROM chats WHERE id = ?1", params![chat], |row| row.get(0)).optional()?.unwrap_or(false);
        let message = Message {
            chat,
            id: &id,
            sender: &sender,
            sender_name: &sender_name,
            from_me,
            ts,
            kind: &kind,
            text: &text,
            quoted: "",
            quoted_id: "",
            status: status::SENT,
            raw: None,
        };
        let line = Self::last_line(db, &message, is_group);
        db.execute("UPDATE chats SET last_ts = ?2, last_text = ?3 WHERE id = ?1", params![chat, ts, line])?;
        Ok(())
    }

    /// Chats with something unread carrying `label` (one of a mail thread's `labels`).
    pub fn unread_labelled(&self, label: &str) -> u32 {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT COUNT(*) FROM chats WHERE unread > 0 AND instr(char(10) || labels || char(10), char(10) || ?1 || char(10)) > 0",
            params![label],
            |row| row.get(0),
        )
        .unwrap_or(0)
    }

    /// Whether a mail of the chat came with attachments.
    pub fn has_attachments(&self, chat: &str) -> Result<bool> {
        let db = self.db.lock().unwrap();
        Ok(db.query_row(
            "SELECT EXISTS (SELECT 1 FROM messages WHERE chat = ?1 AND kind = 'mail' \
             AND json_array_length(CAST(raw AS TEXT), '$.attachments') > 0)",
            params![chat],
            |row| row.get(0),
        )?)
    }

    /// What the service kept of every message of a kind, as (chat, id, kept).
    pub fn kept_of_kind(&self, kind: &str) -> Result<Vec<(String, String, Vec<u8>)>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare("SELECT chat, id, raw FROM messages WHERE kind = ?1 AND raw IS NOT NULL")?;
        let rows = query.query_map(params![kind], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A message read again (the service now reads more of it, or differently): its text
    /// and what was kept of it replace the old, without counting as an edit; the chat's last
    /// line follows. True if we had it.
    pub fn reread(&self, chat: &str, id: &str, text: &str, raw: &[u8]) -> Result<bool> {
        let db = self.db.lock().unwrap();
        let had =
            db.execute("UPDATE messages SET text = ?3, raw = ?4 WHERE chat = ?1 AND id = ?2", params![chat, id, text, raw])? > 0;
        if had {
            Self::last_from_newest(&db, chat)?;
        }
        Ok(had)
    }

    /// Someone mail went to or came from, at `ts` (s); `written` when it was yours to them.
    pub fn note_address(&self, address: &str, name: &str, written: bool, ts: i64) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute(
            "INSERT INTO addresses (address, name, written, last) VALUES (lower(?1), ?2, ?3, ?4)
             ON CONFLICT (address) DO UPDATE SET
                name = CASE WHEN excluded.name != '' THEN excluded.name ELSE addresses.name END,
                written = addresses.written + excluded.written,
                last = MAX(addresses.last, excluded.last)",
            params![address, name, u32::from(written), ts],
        )?;
        Ok(())
    }

    /// How many mails you sent each address, counted again from your sent mail as
    /// (address, name, mails, newest): the counts replace the ones noted one by one.
    pub fn set_written(&self, written: &[(String, String, u32, i64)]) -> Result<()> {
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        tx.execute("UPDATE addresses SET written = 0", [])?;
        for (address, name, count, last) in written {
            tx.execute(
                "INSERT INTO addresses (address, name, written, last) VALUES (lower(?1), ?2, ?3, ?4)
                 ON CONFLICT (address) DO UPDATE SET
                    name = CASE WHEN addresses.name = '' THEN excluded.name ELSE addresses.name END,
                    written = excluded.written,
                    last = MAX(addresses.last, excluded.last)",
                params![address, name, count, last],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// (name, address) of those whose name or address holds `query` (any case), the ones
    /// written to most first, then the latest; never `me`.
    pub fn addresses(&self, query: &str, limit: u32, me: &str) -> Result<Vec<(String, String)>> {
        let db = self.db.lock().unwrap();
        let pattern = format!("%{}%", query.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut q = db.prepare_cached(
            "SELECT name, address FROM addresses WHERE address != lower(?3)
                AND (address LIKE ?1 ESCAPE '\\' OR name LIKE ?1 ESCAPE '\\')
             ORDER BY written DESC, last DESC LIMIT ?2",
        )?;
        let rows = q.query_map(params![pattern, limit, me], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every chat, archived ones too, most recent first.
    pub fn every_chat(&self) -> Result<Vec<Chat>> {
        let db = self.db.lock().unwrap();
        let me = Self::me(&db);
        let sql = format!("{CHAT} WHERE c.last_ts > 0 ORDER BY c.last_ts DESC");
        let mut query = db.prepare_cached(&sql)?;
        let rows = query.query_map(params![now_ms()], |row| Self::chat_row(&db, row, &me))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The archived chats, most recent first (a mail thread that is only a draft isn't one:
    /// it lists among the drafts).
    pub fn archived(&self, limit: u32) -> Result<Vec<Chat>> {
        let db = self.db.lock().unwrap();
        let me = Self::me(&db);
        let sql = format!(
            "{CHAT} WHERE c.last_ts > 0 AND c.archived = 1 AND c.kind != 'mail-draft' ORDER BY c.last_ts DESC LIMIT ?2"
        );
        let mut query = db.prepare_cached(&sql)?;
        let rows = query.query_map(params![now_ms(), limit], |row| Self::chat_row(&db, row, &me))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A person's names. `None` (or empty) leaves one as it is.
    pub fn set_person(&self, id: &str, name: Option<&str>, push_name: Option<&str>) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute(
            "INSERT INTO people (id, name, push_name) VALUES (?1, COALESCE(?2, ''), COALESCE(?3, ''))
             ON CONFLICT (id) DO UPDATE SET
                name = COALESCE(NULLIF(?2, ''), name),
                push_name = COALESCE(NULLIF(?3, ''), push_name)",
            params![id, name, push_name],
        )?;
        Ok(())
    }

    /// `other` is another id of the person kept under `id` (their phone number's, beside the hidden one).
    pub fn set_alias(&self, other: &str, id: &str) -> Result<()> {
        if other == id {
            return Ok(());
        }
        let db = self.db.lock().unwrap();
        db.execute(
            "INSERT INTO people (id, alias_of) VALUES (?1, ?2) ON CONFLICT (id) DO UPDATE SET alias_of = excluded.alias_of",
            params![other, id],
        )?;
        Ok(())
    }

    /// A person as we would call them, if we know.
    /// What to call someone (see `title`): as a chat's title, or (`member`) as one of a
    /// group's. `pushed`: the name they just gave, where none of theirs is kept yet.
    pub fn name_of(&self, id: &str, pushed: &str, member: bool) -> String {
        let db = self.db.lock().unwrap();
        let me = Self::me(&db);
        let sql = format!("SELECT {}", known!("?1"));
        let found: Option<(String, String, String)> =
            db.query_row(&sql, params![id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).optional().ok().flatten();
        let (saved, own, number) = found.unwrap_or_default();
        let own = if own.is_empty() { pushed.to_string() } else { own };
        let is_me = !me.is_empty() && (number == me || id == me);
        title(&saved, &own, &number, id, member, is_me)
    }

    /// Their phone number's id (digits@s.whatsapp.net), if we know it.
    pub fn number_of(&self, id: &str) -> Option<String> {
        if id.ends_with("@s.whatsapp.net") {
            return Some(id.to_string());
        }
        let db = self.db.lock().unwrap();
        let sql = format!("SELECT {}", known!("?1"));
        db.query_row(&sql, params![id], |row| row.get::<_, String>(2)).ok().filter(|number| !number.is_empty())
    }

    /// Whether we know their number.
    pub fn has_number(&self, id: &str) -> bool {
        let db = self.db.lock().unwrap();
        let sql = format!("SELECT {}", known!("?1"));
        db.query_row(&sql, params![id], |row| row.get::<_, String>(2)).is_ok_and(|number| !number.is_empty())
    }

    /// Moves everything kept under one id of a chat to another (the same person under
    /// their phone number and under their hidden id), keeping whichever has the newer line,
    /// and remembers that `from` is `into`'s other id.
    pub fn merge_chat(&self, from: &str, into: &str) -> Result<()> {
        if from == into {
            return Ok(());
        }
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let exists: bool =
            tx.query_row("SELECT COUNT(*) FROM chats WHERE id = ?1", params![from], |row| row.get(0))?;
        if exists {
            Self::chat_exists(&tx, into, false)?;
            tx.execute("UPDATE OR IGNORE messages SET chat = ?2 WHERE chat = ?1", params![from, into])?;
            tx.execute("DELETE FROM messages WHERE chat = ?1", params![from])?;
            tx.execute("UPDATE OR IGNORE reactions SET chat = ?2 WHERE chat = ?1", params![from, into])?;
            tx.execute("DELETE FROM reactions WHERE chat = ?1", params![from])?;
            tx.execute("UPDATE OR IGNORE votes SET chat = ?2 WHERE chat = ?1", params![from, into])?;
            tx.execute("UPDATE OR IGNORE pins SET chat = ?2 WHERE chat = ?1", params![from, into])?;
            tx.execute("DELETE FROM pins WHERE chat = ?1", params![from])?;
            tx.execute("DELETE FROM votes WHERE chat = ?1", params![from])?;
            tx.execute("UPDATE OR IGNORE reasked SET chat = ?2 WHERE chat = ?1", params![from, into])?;
            tx.execute("DELETE FROM reasked WHERE chat = ?1", params![from])?;
            tx.execute(
                "UPDATE chats SET
                    unread = unread + (SELECT unread FROM chats WHERE id = ?1),
                    last_text = CASE WHEN last_ts >= (SELECT last_ts FROM chats WHERE id = ?1) THEN last_text
                                ELSE (SELECT last_text FROM chats WHERE id = ?1) END,
                    last_ts = MAX(last_ts, (SELECT last_ts FROM chats WHERE id = ?1)),
                    muted_until = CASE WHEN muted_until != 0 THEN muted_until
                                  ELSE (SELECT muted_until FROM chats WHERE id = ?1) END,
                    archived = MAX(archived, (SELECT archived FROM chats WHERE id = ?1)),
                    expiration = CASE WHEN expiration != 0 THEN expiration
                                 ELSE (SELECT expiration FROM chats WHERE id = ?1) END
                 WHERE id = ?2",
                params![from, into],
            )?;
            tx.execute("DELETE FROM chats WHERE id = ?1", params![from])?;
        }
        tx.execute(
            "INSERT INTO people (id, name, push_name) SELECT ?2, name, push_name FROM people WHERE id = ?1
             ON CONFLICT (id) DO UPDATE SET
                name = COALESCE(NULLIF(people.name, ''), excluded.name),
                push_name = COALESCE(NULLIF(people.push_name, ''), excluded.push_name)",
            params![from, into],
        )?;
        tx.execute("UPDATE people SET alias_of = ?2 WHERE id = ?1", params![from, into])?;
        tx.commit()?;
        Ok(())
    }

    /// Forgets a chat and its messages.
    pub fn delete_chat(&self, chat: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("DELETE FROM messages WHERE chat = ?1", params![chat])?;
        db.execute("DELETE FROM reactions WHERE chat = ?1", params![chat])?;
        db.execute("DELETE FROM votes WHERE chat = ?1", params![chat])?;
        db.execute("DELETE FROM pins WHERE chat = ?1", params![chat])?;
        db.execute("DELETE FROM reasked WHERE chat = ?1", params![chat])?;
        db.execute("DELETE FROM replies WHERE chat = ?1", params![chat])?;
        db.execute("DELETE FROM chats WHERE id = ?1", params![chat])?;
        Ok(())
    }

    pub fn set_read(&self, chat: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE chats SET unread = 0, marked = 0, mentioned = 0 WHERE id = ?1", params![chat])?;
        Ok(())
    }

    /// A group's subject, if we have it.
    pub fn group_name(&self, chat: &str) -> Option<String> {
        let db = self.db.lock().unwrap();
        db.query_row("SELECT NULLIF(name, '') FROM chats WHERE id = ?1", params![chat], |row| row.get(0))
            .optional()
            .ok()
            .flatten()
            .flatten()
    }

    pub fn muted(&self, chat: &str) -> bool {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT muted_until < 0 OR muted_until > ?2 FROM chats WHERE id = ?1",
            params![chat, now_ms()],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(false)
    }

    /// From now on, groups count as unread only when they name you, or are marked by hand.
    pub fn quiet_groups(&self) {
        self.quiet_groups.store(true, Ordering::Relaxed);
    }

    /// Chats with something unread, as WhatsApp counts them: neither muted nor archived,
    /// and with messages here to read. One that names you counts even muted.
    /// With `quiet_groups`, a group counts only when it names you or is marked by hand.
    pub fn unread(&self) -> u32 {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT COUNT(*) FROM chats
             WHERE (unread > 0 OR marked) AND last_ts > 0 AND archived = 0
                AND (mentioned OR NOT (muted_until < 0 OR muted_until > ?1))
                AND (NOT ?2 OR NOT is_group OR mentioned OR marked OR loud)
                AND (NOT stranger OR mentioned OR marked)",
            params![now_ms(), self.quiet_groups.load(Ordering::Relaxed)],
            |row| row.get(0),
        )
        .unwrap_or(0)
    }

    /// Something unread in `chat` names you or answers you.
    /// The chat's disappearing messages: they go after `seconds` (0: they stay).
    pub fn set_expiration(&self, chat: &str, is_group: bool, seconds: u32) -> Result<()> {
        let db = self.db.lock().unwrap();
        Self::chat_exists(&db, chat, is_group)?;
        db.execute("UPDATE chats SET expiration = ?2 WHERE id = ?1", params![chat, seconds])?;
        Ok(())
    }

    pub fn expiration(&self, chat: &str) -> u32 {
        let db = self.db.lock().unwrap();
        db.query_row("SELECT expiration FROM chats WHERE id = ?1", params![chat], |row| row.get(0)).unwrap_or(0)
    }

    pub fn set_mentioned(&self, chat: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE chats SET mentioned = 1 WHERE id = ?1", params![chat])?;
        Ok(())
    }

    /// `text` with the people it mentions by name (see `with_names`).
    pub fn named(&self, text: &str, group: bool) -> String {
        let db = self.db.lock().unwrap();
        Self::with_names(&db, text, &Self::me(&db), group).0
    }

    fn name_mentions(db: &Connection, shown: &mut Shown, me: &str, group: bool) {
        let (text, named) = Self::with_names(db, &shown.text, me, group);
        shown.text = text;
        shown.for_you = !shown.me && named.iter().any(|one| one.mine);
        (shown.mentions, shown.mention_ids) = named.into_iter().map(|one| (one.name, one.id)).unzip();
        shown.quoted = Self::with_names(db, &shown.quoted, me, group).0;
    }

    /// A text with each one it mentions named. WhatsApp writes a mention as "@" and the
    /// first part of an id (a person's number, their hidden id's digits, a group's), and
    /// says whom it means beside the text, which we needn't keep: the digits find them.
    /// "@all" in a group is everyone. Gives the text as it reads, and whom it names.
    fn with_names(db: &Connection, text: &str, me: &str, group: bool) -> (String, Vec<Named>) {
        if !text.contains('@') {
            return (text.to_string(), Vec::new());
        }
        let mut out = String::with_capacity(text.len());
        let mut named = Vec::new();
        let mut rest = text;
        while let Some(at) = rest.find('@') {
            out.push_str(&rest[..at]);
            let after = &rest[at + 1..];
            let before_ok = out.chars().last().is_none_or(|c| !c.is_alphanumeric() && c != '@');
            let ends_ok = |len: usize| after[len..].chars().next().is_none_or(|c| !c.is_alphanumeric());
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            out.push('@');
            if before_ok && (5..=20).contains(&digits) && ends_ok(digits) {
                let one = Self::mentioned(db, &after[..digits], me);
                out.push_str(&one.name);
                named.push(one);
                rest = &after[digits..];
            } else if before_ok && group && after.starts_with("all") && ends_ok(3) {
                out.push_str("all");
                named.push(Named { name: "all".to_string(), id: String::new(), mine: true });
                rest = &after[3..];
            } else {
                rest = after;
            }
        }
        out.push_str(rest);
        (out, named)
    }

    /// Whom the digits of a mention mean: a person by whichever of their ids we know them
    /// by, named as a group's member is (yourself: "You"); else a group of yours.
    fn mentioned(db: &Connection, user: &str, me: &str) -> Named {
        let sql = format!("SELECT {}", known!("?1"));
        let own_lid = Self::meta_in(db, "lid");
        let mut fallback = None;
        for id in [format!("{user}@lid"), format!("{user}@s.whatsapp.net")] {
            let found: (String, String, String) = db
                .prepare_cached(&sql)
                .and_then(|mut query| query.query_row(params![id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))))
                .unwrap_or_default();
            let (saved, own, number) = found;
            if (!me.is_empty() && (number == me || id == me)) || own_lid.as_deref() == Some(user) {
                return Named { name: "You".to_string(), id, mine: true };
            }
            if !saved.is_empty() || !own.is_empty() {
                return Named { name: title(&saved, &own, &number, &id, true, false), id, mine: false };
            }
            // a number we know is theirs; digits that could be a phone number at all
            let plausible = id.ends_with("@lid") || user.len() <= 13;
            if fallback.is_none() && !number.is_empty() && plausible {
                fallback = Some(Named { name: phone(&number), id, mine: false });
            }
        }
        if let Some(found) = fallback {
            return found;
        }
        // a group (a community's, mentioned in another of its groups)
        let group = format!("{user}@g.us");
        let subject: Option<String> = db
            .query_row("SELECT NULLIF(name, '') FROM chats WHERE id = ?1", params![group], |row| row.get(0))
            .optional()
            .ok()
            .flatten()
            .flatten();
        match subject {
            Some(subject) => Named { name: subject, id: group, mine: false },
            None => Named { name: user.to_string(), id: String::new(), mine: false },
        }
    }

    fn meta_in(db: &Connection, key: &str) -> Option<String> {
        db.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |row| row.get(0)).optional().ok().flatten()
    }

    /// The id of the account's own chat with itself, as a phone number id.
    fn me(db: &Connection) -> String {
        let account: Option<String> =
            db.query_row("SELECT value FROM meta WHERE key = 'account'", [], |row| row.get(0)).optional().ok().flatten();
        account.map_or_else(String::new, |account| format!("{}@s.whatsapp.net", account.trim_start_matches('+')))
    }

    fn chat_row(db: &Connection, row: &rusqlite::Row, me: &str) -> rusqlite::Result<Chat> {
        let id: String = row.get(0)?;
        let subject: String = row.get(1)?;
        let (saved, own, number): (String, String, String) = (row.get(2)?, row.get(3)?, row.get(4)?);
        let group: bool = row.get(5)?;
        let (name, about) = if group {
            (if subject.is_empty() { fallback_name(&id) } else { subject }, String::new())
        } else {
            let is_me = !me.is_empty() && (number == me || id == me);
            let name = title(&saved, &own, &number, &id, false, is_me);
            // their own name beside a title that isn't it, as WhatsApp shows
            let about = if saved.is_empty() && !is_me && !own.trim().is_empty() && !name.contains(own.trim()) {
                format!("~\u{202f}{}", own.trim())
            } else {
                String::new()
            };
            (name, about)
        };
        Ok(Chat {
            id,
            name,
            group,
            unread: row.get(6)?,
            ts: row.get(7)?,
            last: Self::with_names(db, &row.get::<_, String>(8)?, me, group).0,
            muted: row.get(9)?,
            archived: row.get(10)?,
            picture: String::new(),
            about,
            pinned: row.get(12)?,
            marked: row.get(13)?,
            mentioned: row.get(14)?,
            expiration: row.get(15)?,
            stranger: row.get(16)?,
            kind: row.get(17)?,
            readonly: row.get(18)?,
            labels: row.get::<_, String>(19)?.lines().map(str::to_string).collect(),
            draft: row.get(20)?,
            person: row.get(21)?,
            org: row.get(22)?,
            members: row.get(23)?,
            loud: row.get(24)?,
            ..Chat::default()
        })
    }

    pub fn chat(&self, chat: &str) -> Result<Option<Chat>> {
        let db = self.db.lock().unwrap();
        let me = Self::me(&db);
        let sql = format!("{CHAT} WHERE c.id = ?2");
        Ok(db.query_row(&sql, params![now_ms(), chat], |row| Self::chat_row(&db, row, &me)).optional()?)
    }

    /// Most recent first; archived chats are left out. With `search` (a part of a name,
    /// any case) it's everyone and every group by that name instead: archived chats too,
    /// and contacts and groups with no messages yet (time 0), to start one.
    pub fn chats(&self, limit: u32, search: &str) -> Result<Vec<Chat>> {
        let db = self.db.lock().unwrap();
        let search = search.trim();
        let me = Self::me(&db);
        if search.is_empty() {
            // pinned ones first, the last pinned at the top
            let sql = format!(
                "{CHAT} WHERE c.last_ts > 0 AND c.archived = 0 ORDER BY c.pinned DESC, c.last_ts DESC LIMIT ?2"
            );
            let mut query = db.prepare_cached(&sql)?;
            let rows = query.query_map(params![now_ms(), limit], |row| Self::chat_row(&db, row, &me))?;
            return Ok(rows.collect::<rusqlite::Result<_>>()?);
        }
        let pattern = format!("%{}%", search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let sql = format!(
            "{CHAT} WHERE (c.last_ts > 0 OR c.is_group) AND
                (c.name LIKE ?3 ESCAPE '\\' OR p.name LIKE ?3 ESCAPE '\\' OR p.push_name LIKE ?3 ESCAPE '\\')
             UNION ALL
             SELECT p.id, '', {}, 0, 0, 0, '', 0, 0, p.name, 0, 0, 0, 0, 0, '', 0, '', '', '', '', 0, 0 FROM people p
             WHERE p.alias_of = '' AND p.name LIKE ?3 ESCAPE '\\'
                AND NOT EXISTS (SELECT 1 FROM chats c WHERE c.id = p.id AND c.last_ts > 0)
             ORDER BY 8 DESC, 12 COLLATE NOCASE LIMIT ?2",
            known!("p.id")
        );
        let mut query = db.prepare_cached(&sql)?;
        let rows = query.query_map(params![now_ms(), limit, pattern], |row| Self::chat_row(&db, row, &me))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn shown(row: &rusqlite::Row) -> rusqlite::Result<Shown> {
        Ok(Shown {
            id: row.get(0)?,
            sender: row.get(1)?,
            name: {
                let (sender, pushed): (String, String) = (row.get(1)?, row.get(2)?);
                let (saved, own, number): (String, String, String) = (row.get(12)?, row.get(13)?, row.get(14)?);
                // (the name it came with, where we have kept none of theirs)
                let own = if own.is_empty() { pushed } else { own };
                if sender.is_empty() { String::new() } else { title(&saved, &own, &number, &sender, true, false) }
            },
            me: row.get(3)?,
            ts: row.get(4)?,
            kind: row.get(5)?,
            text: row.get(6)?,
            quoted: row.get(7)?,
            status: row.get(8)?,
            media: row.get(9)?,
            reactions: row.get(10)?,
            edited: row.get(11)?,
            starred: row.get(15)?,
            reacted: row.get(16)?,
            parent: row.get(17)?,
            in_chat: row.get(18)?,
            replies: row.get(19)?,
            last_reply: row.get(20)?,
            // (ids for now: `name_repliers` names them)
            repliers: row.get::<_, String>(21)?.lines().map(|id| (id.to_string(), String::new())).collect(),
            following: row.get(22)?,
            unread_replies: row.get(23)?,
            quoted_id: row.get(24)?,
            ..Shown::default()
        })
    }

    /// The repliers of a message as names (they come from `shown` as ids).
    fn name_repliers(db: &Connection, shown: &mut Shown) {
        if shown.repliers.is_empty() {
            return;
        }
        let sql = format!("SELECT {}", known!("?1"));
        for (who, _) in &mut shown.repliers {
            let found: (String, String, String) = db
                .prepare_cached(&sql)
                .and_then(|mut query| query.query_row(params![&*who], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))))
                .unwrap_or_default();
            *who = title(&found.0, &found.1, &found.2, who, true, false);
        }
    }

    // The sender's name: the address book's, else their own, else their number where we know it.
    const SHOWN: &str = concat!(
        "SELECT m.id, m.sender, m.sender_name,
            m.from_me, m.ts, m.kind, m.text, m.quoted, m.status, m.media,
            COALESCE((SELECT group_concat(emoji || CASE WHEN n > 1 THEN ' ' || n ELSE '' END, ' ') FROM
                (SELECT emoji, COUNT(*) n FROM reactions r WHERE r.chat = m.chat AND r.message = m.id
                 GROUP BY emoji ORDER BY n DESC, emoji)), ''),
            m.edited, ",
        known!("m.sender"),
        ", m.starred,
            COALESCE((SELECT emoji FROM reactions r WHERE r.chat = m.chat AND r.message = m.id AND r.sender = ''), ''),
            m.parent, m.in_chat, COALESCE(rp.count, 0), COALESCE(rp.last_ts, 0), COALESCE(rp.repliers, ''),
            COALESCE(rp.following, 0), COALESCE(rp.unread, 0), m.quoted_id
            FROM messages m LEFT JOIN replies rp ON rp.chat = m.chat AND rp.parent = m.id"
    );

    /// The `limit` messages up to `before` (s; 0 for the newest), oldest first. A page
    /// ends on a second that the next one starts with: ask from the oldest shown, and
    /// skip the ones already had. Replies are left out, but those sent to the chat too.
    pub fn messages(&self, chat: &str, before: i64, limit: u32) -> Result<Vec<Shown>> {
        let db = self.db.lock().unwrap();
        let me = Self::me(&db);
        let before = if before <= 0 { i64::MAX } else { before };
        let sql = format!(
            "{} WHERE m.chat = ?1 AND m.ts <= ?2 AND (m.parent = '' OR m.in_chat = 1) ORDER BY m.ts DESC, m.id DESC LIMIT ?3",
            Self::SHOWN
        );
        let mut query = db.prepare_cached(&sql)?;
        let rows = query.query_map(params![chat, before, limit], Self::shown)?;
        let mut rows: Vec<Shown> = rows.collect::<rusqlite::Result<_>>()?;
        rows.reverse();
        for row in &mut rows {
            Self::name_mentions(&db, row, &me, chat.ends_with("@g.us"));
            Self::name_repliers(&db, row);
        }
        Ok(rows)
    }

    /// A message's replies, as `messages` pages a chat: the `limit` up to `before` (s; 0 for
    /// the newest), oldest first.
    pub fn replies(&self, chat: &str, parent: &str, before: i64, limit: u32) -> Result<Vec<Shown>> {
        let db = self.db.lock().unwrap();
        let me = Self::me(&db);
        let before = if before <= 0 { i64::MAX } else { before };
        let sql = format!(
            "{} WHERE m.chat = ?1 AND m.parent = ?2 AND m.ts <= ?3 ORDER BY m.ts DESC, m.id DESC LIMIT ?4",
            Self::SHOWN
        );
        let mut query = db.prepare_cached(&sql)?;
        let rows = query.query_map(params![chat, parent, before, limit], Self::shown)?;
        let mut rows: Vec<Shown> = rows.collect::<rusqlite::Result<_>>()?;
        rows.reverse();
        for row in &mut rows {
            Self::name_mentions(&db, row, &me, chat.ends_with("@g.us"));
        }
        Ok(rows)
    }

    pub fn message(&self, chat: &str, id: &str) -> Result<Option<Shown>> {
        let db = self.db.lock().unwrap();
        let sql = format!("{} WHERE m.chat = ?1 AND m.id = ?2", Self::SHOWN);
        let mut shown = db.query_row(&sql, params![chat, id], Self::shown).optional()?;
        if let Some(shown) = shown.as_mut() {
            Self::name_mentions(&db, shown, &Self::me(&db), chat.ends_with("@g.us"));
            Self::name_repliers(&db, shown);
        }
        Ok(shown)
    }

    /// Adds a reply to `parent`'s replies (`in_chat`: sent to the chat too). Only one sent to
    /// the chat moves the chat's last line or counts toward its unread; a `live` one counts
    /// toward the replies' own unread while they're followed (ours reads them). False when
    /// we already had it.
    pub fn add_reply(&self, m: &Message, parent: &str, in_chat: bool, is_group: bool, live: bool) -> Result<bool> {
        let db = self.db.lock().unwrap();
        Self::chat_exists(&db, m.chat, is_group)?;
        let added = db.execute(
            "INSERT INTO messages (chat, id, sender, sender_name, from_me, ts, kind, text, quoted, quoted_id, status, raw, parent, in_chat)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14) ON CONFLICT DO NOTHING",
            params![m.chat, m.id, m.sender, m.sender_name, m.from_me, m.ts, m.kind, m.text, m.quoted, m.quoted_id, m.status, m.raw, parent, in_chat],
        )? > 0;
        if !added {
            return Ok(false);
        }
        if !m.from_me && !m.sender_name.is_empty() && !m.sender.is_empty() {
            db.execute(
                "INSERT INTO people (id, push_name) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET push_name = excluded.push_name",
                params![m.sender, m.sender_name],
            )?;
        }
        if in_chat {
            let line = Self::last_line(&db, m, is_group);
            db.execute(
                "UPDATE chats SET last_ts = ?2, last_text = ?3 WHERE id = ?1 AND last_ts <= ?2",
                params![m.chat, m.ts, line],
            )?;
            if live && m.kind != "notice" {
                let unread = if m.from_me { "0" } else { "unread + 1" };
                db.execute(&format!("UPDATE chats SET unread = {unread} WHERE id = ?1"), params![m.chat])?;
            }
        }
        if live && m.kind != "notice" {
            let unread = if m.from_me { "0" } else { "unread + 1" };
            db.execute(
                &format!("UPDATE replies SET unread = {unread} WHERE chat = ?1 AND parent = ?2 AND following = 1"),
                params![m.chat, parent],
            )?;
            if m.from_me {
                db.execute("UPDATE replies SET mentioned = 0 WHERE chat = ?1 AND parent = ?2", params![m.chat, parent])?;
            }
        }
        Ok(true)
    }

    /// What the service says of a message's replies: how many, the last one's time (s), who
    /// answered (the newest first), and (`None`: as it is) whether you follow them.
    pub fn set_replies(
        &self,
        chat: &str,
        parent: &str,
        count: u32,
        last_ts: i64,
        repliers: &[String],
        following: Option<bool>,
    ) -> Result<()> {
        let db = self.db.lock().unwrap();
        let repliers: Vec<&str> = repliers.iter().map(String::as_str).take(REPLIERS).collect();
        db.execute(
            "INSERT INTO replies (chat, parent, count, last_ts, repliers, following) VALUES (?1, ?2, ?3, ?4, ?5, COALESCE(?6, 0))
             ON CONFLICT (chat, parent) DO UPDATE SET count = excluded.count, last_ts = excluded.last_ts,
                repliers = excluded.repliers, following = COALESCE(?6, replies.following)",
            params![chat, parent, count, last_ts, repliers.join("\n"), following],
        )?;
        if following == Some(false) {
            db.execute("UPDATE replies SET unread = 0, mentioned = 0 WHERE chat = ?1 AND parent = ?2", params![chat, parent])?;
        }
        Ok(())
    }

    /// You follow a message's replies, or no longer.
    pub fn set_following(&self, chat: &str, parent: &str, following: bool) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute(
            "INSERT INTO replies (chat, parent, following) VALUES (?1, ?2, ?3)
             ON CONFLICT (chat, parent) DO UPDATE SET following = excluded.following",
            params![chat, parent, following],
        )?;
        if !following {
            db.execute("UPDATE replies SET unread = 0, mentioned = 0 WHERE chat = ?1 AND parent = ?2", params![chat, parent])?;
        }
        Ok(())
    }

    /// How far a message's replies were read (the service's mark), and how many are left
    /// unread; none left clears their mention.
    pub fn set_replies_read(&self, chat: &str, parent: &str, read_ts: &str, unread: u32) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute(
            "INSERT INTO replies (chat, parent, read_ts, unread) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (chat, parent) DO UPDATE SET read_ts = excluded.read_ts, unread = excluded.unread,
                mentioned = CASE WHEN excluded.unread = 0 THEN 0 ELSE replies.mentioned END",
            params![chat, parent, read_ts, unread],
        )?;
        Ok(())
    }

    /// How many of a message's replies we hold.
    pub fn held_replies(&self, chat: &str, parent: &str) -> u32 {
        let db = self.db.lock().unwrap();
        db.query_row("SELECT COUNT(*) FROM messages WHERE chat = ?1 AND parent = ?2", params![chat, parent], |row| row.get(0))
            .unwrap_or(0)
    }

    /// Something unread names you, or (no longer) nothing does: as the service counts it.
    pub fn set_mention(&self, chat: &str, mentioned: bool) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE chats SET mentioned = ?2 WHERE id = ?1", params![chat, mentioned])?;
        Ok(())
    }

    /// Something unread among a message's replies names you.
    pub fn set_replies_mentioned(&self, chat: &str, parent: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE replies SET mentioned = 1 WHERE chat = ?1 AND parent = ?2", params![chat, parent])?;
        Ok(())
    }

    /// What is kept of a message's replies, if anything.
    pub fn replies_of(&self, chat: &str, parent: &str) -> Option<Replies> {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT count, last_ts, repliers, following, unread, mentioned, read_ts FROM replies WHERE chat = ?1 AND parent = ?2",
            params![chat, parent],
            |row| {
                Ok(Replies {
                    count: row.get(0)?,
                    last_ts: row.get(1)?,
                    repliers: row.get::<_, String>(2)?.lines().map(str::to_string).collect(),
                    following: row.get(3)?,
                    unread: row.get(4)?,
                    mentioned: row.get(5)?,
                    read_ts: row.get(6)?,
                })
            },
        )
        .optional()
        .ok()
        .flatten()
    }

    /// The replies you follow, as (chat, parent): those with something unread first, then
    /// the latest answered.
    pub fn followed_replies(&self, limit: u32) -> Result<Vec<(String, String)>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare_cached(
            "SELECT chat, parent FROM replies WHERE following = 1 ORDER BY unread > 0 DESC, last_ts DESC LIMIT ?1",
        )?;
        let rows = query.query_map(params![limit], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Replies you follow and haven't read, in all; and whether one of them names you.
    pub fn unread_replies(&self) -> (u32, bool) {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT COALESCE(SUM(unread), 0), COALESCE(MAX(mentioned), 0) FROM replies WHERE following = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap_or((0, false))
    }

    /// Of the replies you follow in a chat, how many you haven't read, and the message whose
    /// unread replies came last (its parent's id, and the newest reply held: id and time).
    pub fn unread_replies_in(&self, chat: &str) -> (u32, Option<(String, String, i64)>) {
        let db = self.db.lock().unwrap();
        let total: u32 = db
            .query_row(
                "SELECT COALESCE(SUM(unread), 0) FROM replies WHERE chat = ?1 AND following = 1 AND unread > 0",
                params![chat],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if total == 0 {
            return (0, None);
        }
        let newest = db
            .query_row(
                "SELECT r.parent, m.id, m.ts FROM replies r JOIN messages m ON m.chat = r.chat AND m.parent = r.parent
                 WHERE r.chat = ?1 AND r.following = 1 AND r.unread > 0 ORDER BY m.ts DESC, m.id DESC LIMIT 1",
                params![chat],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();
        (total, newest)
    }

    /// Forgets the messages of `chat` but those in `keep` (a list the service gives whole);
    /// the ones forgotten.
    pub fn keep_only(&self, chat: &str, keep: &[String]) -> Result<Vec<String>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare("SELECT id FROM messages WHERE chat = ?1")?;
        let held: Vec<String> = query.query_map(params![chat], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        let gone: Vec<String> = held.into_iter().filter(|id| !keep.contains(id)).collect();
        for id in &gone {
            db.execute("DELETE FROM messages WHERE chat = ?1 AND id = ?2", params![chat, id])?;
        }
        Ok(gone)
    }

    /// A message's text and kept form changed (a scheduled message rewritten), not as an edit.
    pub fn rewrite(&self, chat: &str, id: &str, ts: i64, text: &str, raw: &[u8]) -> Result<bool> {
        let db = self.db.lock().unwrap();
        Ok(db.execute("UPDATE messages SET ts = ?3, text = ?4, raw = ?5 WHERE chat = ?1 AND id = ?2", params![chat, id, ts, text, raw])? > 0)
    }

    /// The one person a one-to-one chat is with, a chat's company and how many are in it.
    /// `None` leaves one as it is.
    pub fn set_details(&self, chat: &str, person: Option<&str>, org: Option<&str>, members: Option<u32>) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute(
            "UPDATE chats SET person = COALESCE(?2, person), org = COALESCE(?3, org), members = COALESCE(?4, members)
             WHERE id = ?1",
            params![chat, person, org, members],
        )?;
        Ok(())
    }

    /// A group that counts every message it gets, even with `quiet_groups` (one whose
    /// notifications are for everything), or only those naming you again.
    pub fn set_loud(&self, chat: &str, loud: bool) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("UPDATE chats SET loud = ?2 WHERE id = ?1", params![chat, loud])?;
        Ok(())
    }

    /// The newest message of a chat we hold (replies left out but those sent to the chat
    /// too), as (id, time).
    pub fn newest(&self, chat: &str) -> Option<(String, i64)> {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT id, ts FROM messages WHERE chat = ?1 AND (parent = '' OR in_chat = 1) ORDER BY ts DESC, id DESC LIMIT 1",
            params![chat],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    }

    /// The newest of a message's replies we hold, as (id, time).
    pub fn newest_reply(&self, chat: &str, parent: &str) -> Option<(String, i64)> {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT id, ts FROM messages WHERE chat = ?1 AND parent = ?2 ORDER BY ts DESC, id DESC LIMIT 1",
            params![chat, parent],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    }

    /// Every chat's id (those with no messages yet too).
    pub fn chat_ids(&self) -> Result<Vec<String>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare("SELECT id FROM chats")?;
        let rows = query.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The newest incoming messages of a chat, as (id, sender): what a read receipt names.
    pub fn unread_messages(&self, chat: &str) -> Result<Vec<(String, String)>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare_cached(
            "SELECT id, sender FROM messages WHERE chat = ?1 AND from_me = 0
             ORDER BY ts DESC LIMIT (SELECT MAX(unread, 1) FROM chats WHERE id = ?1)",
        )?;
        let rows = query.query_map(params![chat], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Something the service wants remembered about itself (whose account this is).
    pub fn meta(&self, key: &str) -> Option<String> {
        let db = self.db.lock().unwrap();
        db.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |row| row.get(0)).optional().ok().flatten()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Forgets everything: another account is about to use this store.
    pub fn wipe(&self) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute_batch(
            "DELETE FROM messages; DELETE FROM reactions; DELETE FROM chats; DELETE FROM people; DELETE FROM meta;
             DELETE FROM addresses; DELETE FROM replies;",
        )?;
        Ok(())
    }

    /// How many messages of a chat we hold, and the oldest as (id, from me, time).
    pub fn oldest(&self, chat: &str) -> Result<(u32, Option<Oldest>)> {
        let db = self.db.lock().unwrap();
        let count = db.query_row("SELECT COUNT(*) FROM messages WHERE chat = ?1", params![chat], |row| row.get(0))?;
        let oldest = db
            .query_row(
                "SELECT id, from_me, ts FROM messages WHERE chat = ?1 ORDER BY ts ASC, id ASC LIMIT 1",
                params![chat],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        Ok((count, oldest))
    }

    /// The oldest message of a chat we hold, replies left out (but those sent to the chat
    /// too), as (id, time).
    pub fn oldest_in_chat(&self, chat: &str) -> Option<(String, i64)> {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT id, ts FROM messages WHERE chat = ?1 AND (parent = '' OR in_chat = 1) ORDER BY ts ASC, id ASC LIMIT 1",
            params![chat],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    }

    /// The oldest message we hold of one thread in a chat (a forum's topic), by number: what
    /// `topic_of` (read from its raw form) says it's in. 0 when we hold none.
    pub fn oldest_in_topic(&self, chat: &str, topic: u32, topic_of: impl Fn(&[u8]) -> Option<u32>) -> i32 {
        let db = self.db.lock().unwrap();
        let Ok(mut query) = db.prepare("SELECT id, raw FROM messages WHERE chat = ?1 AND raw IS NOT NULL ORDER BY ts ASC")
        else {
            return 0;
        };
        let Ok(rows) = query.query_map(params![chat], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?)))
        else {
            return 0;
        };
        rows.flatten()
            .find(|(_, raw)| topic_of(raw) == Some(topic))
            .and_then(|(id, _)| id.parse().ok())
            .unwrap_or(0)
    }

    /// Chats whose id ends with `suffix` ("@newsletter"), for dropping a kind we don't keep.
    pub fn chats_ending(&self, suffix: &str) -> Result<Vec<String>> {
        let db = self.db.lock().unwrap();
        let mut query = db.prepare("SELECT id FROM chats WHERE id LIKE '%' || ?1")?;
        let rows = query.query_map(params![suffix], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message<'a>(chat: &'a str, id: &'a str, sender: &'a str, name: &'a str, me: bool, ts: i64, text: &'a str) -> Message<'a> {
        Message {
            chat,
            id,
            sender,
            sender_name: name,
            from_me: me,
            ts,
            kind: "text",
            text,
            quoted: "",
            quoted_id: "",
            status: status::SENT,
            raw: None,
        }
    }

    #[test]
    fn preview_is_one_short_line() {
        assert_eq!(preview("a\n\n  b\tc"), "a b c");
        let long = "x".repeat(500);
        let short = preview(&long);
        assert_eq!(short.chars().count(), PREVIEW_CHARS + 1);
        assert!(short.ends_with('…'));
        assert_eq!(preview("नमस्ते दुनिया"), "नमस्ते दुनिया");
    }

    #[test]
    fn fallback_names() {
        assert_eq!(fallback_name("155501@s.whatsapp.net"), "+155501");
        assert_eq!(phone("919876543210@s.whatsapp.net"), "+91 98765 43210");
        assert_eq!(phone("4915112345678"), "+4915112345678");
    }

    #[test]
    fn names_as_whatsapp_gives_them() {
        // saved name; else the number; else their own name, marked; a member's own name before the number
        assert_eq!(title("Alice Smith", "alice_99", "15555550100@s.whatsapp.net", "5@lid", false, false), "Alice Smith");
        assert_eq!(title("", "alice_99", "15555550100@s.whatsapp.net", "5@lid", false, false), "+15555550100");
        assert_eq!(title("", "alice_99", "15555550100@s.whatsapp.net", "5@lid", true, false), "~\u{202f}alice_99");
        assert_eq!(title("", "alice_99", "", "5@lid", false, false), "~\u{202f}alice_99");
        assert_eq!(title("", "", "", "5@lid", false, false), "5");
        assert_eq!(title("Me", "", "", "5@lid", false, true), "Me (You)");
        assert_eq!(title("", "", "", "5@lid", false, true), "You");

        let store = Store::in_memory().unwrap();
        store.set_meta("account", "+15555550199").unwrap();
        store.add_message(&message("5@lid", "m1", "5@lid", "alice_99", false, 10, "hi"), false, true).unwrap();
        store.set_person("15555550100@s.whatsapp.net", None, None).unwrap();
        store.set_alias("15555550100@s.whatsapp.net", "5@lid").unwrap();
        let chat = store.chat("5@lid").unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.about.as_str()), ("+15555550100", "~\u{202f}alice_99"));
        // a name saved under their other id still names them
        store.set_person("15555550100@s.whatsapp.net", Some("Alice Smith"), None).unwrap();
        let chat = store.chat("5@lid").unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.about.as_str()), ("Alice Smith", ""));
        // yourself
        store.add_message(&message("15555550199@s.whatsapp.net", "m2", "", "", true, 11, "note"), false, true).unwrap();
        assert_eq!(store.chat("15555550199@s.whatsapp.net").unwrap().unwrap().name, "You");
        assert_eq!(fallback_name("155501:3@s.whatsapp.net"), "+155501");
        assert_eq!(fallback_name("1234@lid"), "1234");
    }

    #[test]
    fn a_thread_with_a_file_is_attached() {
        let store = Store::in_memory().unwrap();
        let mail = |chat, id, ts, raw: &'static str| Message { kind: "mail", raw: Some(raw.as_bytes()), ..message(chat, id, "a@b", "A", false, ts, "") };
        store.add_message(&mail("t1", "m1", 10, r#"{"attachments":[]}"#), false, false).unwrap();
        store.add_message(&mail("t1", "m2", 11, r#"{"attachments":[["menu.pdf","application/pdf",9]]}"#), false, false).unwrap();
        store.add_message(&mail("t2", "m3", 12, r#"{"attachments":[]}"#), false, false).unwrap();
        assert!(store.has_attachments("t1").unwrap());
        assert!(!store.has_attachments("t2").unwrap());
        assert!(!store.has_attachments("t3").unwrap());
    }

    #[test]
    fn unread_counts_and_resets() {
        let store = Store::in_memory().unwrap();
        let a = "1@lid";
        assert!(store.add_message(&message(a, "m1", a, "Alice", false, 10, "hi"), false, true).unwrap());
        assert!(store.add_message(&message(a, "m2", a, "Alice", false, 11, "there"), false, true).unwrap());
        // the same message again changes nothing
        assert!(!store.add_message(&message(a, "m2", a, "Alice", false, 11, "there"), false, true).unwrap());
        assert_eq!(store.unread(), 1); // chats, not messages
        let chat = store.chat(a).unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.unread, chat.last.as_str(), chat.ts), ("~\u{202f}Alice", 2, "there", 11));
        assert_eq!(store.unread_messages(a).unwrap().len(), 2);
        // answering from any device reads the chat
        store.add_message(&message(a, "m3", "", "", true, 12, "yo"), false, true).unwrap();
        assert_eq!(store.unread(), 0);
        assert_eq!(store.chat(a).unwrap().unwrap().last, "You: yo");
    }

    #[test]
    fn history_does_not_count_as_unread_or_move_the_last_line_back() {
        let store = Store::in_memory().unwrap();
        let a = "1@lid";
        store.add_message(&message(a, "new", a, "", false, 100, "new"), false, true).unwrap();
        store.add_message(&message(a, "old", a, "", false, 50, "old"), false, false).unwrap();
        let chat = store.chat(a).unwrap().unwrap();
        assert_eq!((chat.unread, chat.last.as_str(), chat.ts), (1, "new", 100));
        let shown = store.messages(a, 0, 10).unwrap();
        assert_eq!(shown.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["old", "new"]);
        assert_eq!(store.messages(a, 99, 10).unwrap().len(), 1);
        assert_eq!(store.messages(a, 100, 10).unwrap().len(), 2);
    }

    #[test]
    fn muted_and_archived_chats_stay_out_of_the_count() {
        let store = Store::in_memory().unwrap();
        for (chat, id) in [("1@lid", "a"), ("2@lid", "b"), ("3@lid", "c"), ("4@lid", "d")] {
            store.add_message(&message(chat, id, chat, "", false, 10, "x"), false, true).unwrap();
        }
        store.describe_chat("1@lid", false, None, None, Some(-1), None).unwrap();
        store.describe_chat("2@lid", false, None, None, None, Some(true)).unwrap();
        store.describe_chat("3@lid", false, None, None, Some(now_ms() - 1000), None).unwrap(); // a mute that ended
        assert_eq!(store.unread(), 2);
        // a chat the phone counts unread but has nothing here (older than the history) is left out
        store.describe_chat("5@lid", false, None, Some(7), None, None).unwrap();
        assert_eq!(store.unread(), 2);
        assert!(store.muted("1@lid"));
        assert!(!store.muted("3@lid"));
        let listed: Vec<String> = store.chats(10, "").unwrap().into_iter().map(|c| c.id).collect();
        assert!(!listed.contains(&"2@lid".to_string()));
        assert_eq!(listed.len(), 3);
    }

    #[test]
    fn names_address_book_over_push_name_and_groups_say_who() {
        let store = Store::in_memory().unwrap();
        let g = "9@g.us";
        store.describe_chat(g, true, Some("Family"), None, None, None).unwrap();
        store.add_message(&message(g, "m1", "5@lid", "alice_99", false, 10, "hello all"), true, true).unwrap();
        assert_eq!(store.chat(g).unwrap().unwrap().last, "alice_99: hello all");
        store.set_person("5@lid", Some("Alice Smith"), None).unwrap();
        store.add_message(&message(g, "m2", "5@lid", "alice_99", false, 11, "again"), true, true).unwrap();
        let chat = store.chat(g).unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.last.as_str(), chat.group), ("Family", "Alice: again", true));
        assert_eq!(store.messages(g, 0, 10).unwrap()[0].name, "Alice Smith");
        assert_eq!(store.name_of("5@lid", "", true), "Alice Smith");
        // a person's name never lands on a chat row, and an empty name changes nothing
        store.set_person("5@lid", Some(""), Some("")).unwrap();
        assert_eq!(store.name_of("5@lid", "", true), "Alice Smith");
        assert_eq!(store.chats(10, "fam").unwrap().len(), 1);
        assert_eq!(store.chats(10, "zzz").unwrap().len(), 0);
        assert_eq!(store.chats(10, "%").unwrap().len(), 0);
        // a search also finds who there is no chat with yet, once, under the id they're kept by
        store.set_person("77@lid", Some("Alice Davies"), None).unwrap();
        store.set_person("9177@s.whatsapp.net", Some("Alice Davies"), None).unwrap();
        store.merge_chat("9177@s.whatsapp.net", "77@lid").unwrap();
        let found = store.chats(10, "alice").unwrap();
        assert_eq!(found.iter().map(|c| (c.id.as_str(), c.ts)).collect::<Vec<_>>(), [("77@lid", 0), ("5@lid", 0)]);
        assert_eq!(store.chats(10, "").unwrap().len(), 1);
    }

    #[test]
    fn mentions_read_as_names() {
        let store = Store::in_memory().unwrap();
        store.set_meta("account", "+15555550199").unwrap();
        store.set_meta("lid", "555000000000001").unwrap();
        store.set_person("111222333444555@lid", Some("Alice"), None).unwrap();
        store.set_person("222333444555666@lid", None, Some("Frank")).unwrap();
        store.set_person("15555550100@s.whatsapp.net", None, None).unwrap();
        store.set_alias("15555550100@s.whatsapp.net", "333444555666777@lid").unwrap();
        let text = "@111222333444555 and @222333444555666, @333444555666777 @15555550101 \
                    @555000000000001 @15555550199 @999888777666555 a@12345678";
        let chat = "1@g.us";
        store.add_message(&message(chat, "m", "111222333444555@lid", "", false, 10, text), true, true).unwrap();
        let shown = store.message(chat, "m").unwrap().unwrap();
        assert_eq!(
            shown.text,
            "@Alice and @~\u{202f}Frank, @+15555550100 @+15555550101 @You @You @999888777666555 a@12345678"
        );
        assert_eq!(shown.mentions.len(), 7);
        assert!(store.chat(chat).unwrap().unwrap().last.contains("@Alice"));
        assert_eq!(shown.mention_ids[0], "111222333444555@lid");
        assert!(shown.for_you);
        // everyone, in a group; a group of yours, by its digits
        store.describe_chat("120363000000000001@g.us", true, Some("Hikers"), None, None, None).unwrap();
        let text = "@all see @120363000000000001";
        store.add_message(&message(chat, "e", "111222333444555@lid", "", false, 10, text), true, false).unwrap();
        let shown = store.message(chat, "e").unwrap().unwrap();
        assert_eq!((shown.text.as_str(), shown.for_you), ("@all see @Hikers", true));
        assert_eq!(shown.mention_ids, ["", "120363000000000001@g.us"]);
        // in a chat with one person, "@all" is only words
        store.add_message(&message("1@lid", "a", "1@lid", "", false, 10, "@all"), false, false).unwrap();
        assert!(store.message("1@lid", "a").unwrap().unwrap().mentions.is_empty());
        // one that names you counts even muted, until read
        store.describe_chat(chat, true, Some("G"), None, Some(-1), None).unwrap();
        store.set_read(chat).unwrap();
        assert_eq!(store.unread(), 0);
        store.add_message(&message(chat, "n", "111222333444555@lid", "", false, 11, "@555000000000001"), true, true).unwrap();
        assert_eq!(store.unread(), 0);
        store.set_mentioned(chat).unwrap();
        assert_eq!((store.unread(), store.chat(chat).unwrap().unwrap().mentioned), (1, true));
        store.set_read(chat).unwrap();
        assert_eq!(store.unread(), 0);
    }

    #[test]
    fn quiet_groups_count_only_when_they_name_you() {
        let store = Store::in_memory().unwrap();
        store.add_message(&message("1", "a", "1", "", false, 10, "hi"), false, true).unwrap();
        store.add_message(&message("-5", "a", "2", "", false, 10, "all"), true, true).unwrap();
        assert_eq!(store.unread(), 2); // (as WhatsApp counts)
        store.quiet_groups();
        assert_eq!(store.unread(), 1);
        store.set_mentioned("-5").unwrap();
        assert_eq!(store.unread(), 2);
        store.set_read("-5").unwrap();
        store.add_message(&message("-5", "b", "2", "", false, 11, "more"), true, true).unwrap();
        assert_eq!(store.unread(), 1);
        store.set_marked("-5", true, true).unwrap();
        assert_eq!(store.unread(), 2);
        // someone not among your contacts: shown, never counted (a chat there is: none made)
        store.set_stranger("7", true).unwrap();
        assert!(store.chat("7").unwrap().is_none());
        store.set_stranger("1", true).unwrap();
        assert_eq!(store.unread(), 1);
        assert!(store.chat("1").unwrap().unwrap().stranger);
    }

    #[test]
    fn pinned_first_marked_counts_archived_apart() {
        let store = Store::in_memory().unwrap();
        for (chat, ts) in [("1@lid", 10), ("2@lid", 20), ("3@lid", 30)] {
            store.add_message(&message(chat, "m", chat, "", false, ts, "x"), false, false).unwrap();
        }
        let order = |store: &Store| store.chats(10, "").unwrap().into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(order(&store), ["3@lid", "2@lid", "1@lid"]);
        // pinned first, the last pinned at the top
        store.set_pinned("1@lid", false, 100).unwrap();
        store.set_pinned("2@lid", false, 200).unwrap();
        assert_eq!(order(&store), ["2@lid", "1@lid", "3@lid"]);
        assert!(store.chat("1@lid").unwrap().unwrap().pinned);
        store.set_pinned("2@lid", false, 0).unwrap();
        assert_eq!(order(&store), ["1@lid", "3@lid", "2@lid"]);
        // marked unread counts as unread until read
        assert_eq!(store.unread(), 0);
        store.set_marked("3@lid", false, true).unwrap();
        assert_eq!((store.unread(), store.chat("3@lid").unwrap().unwrap().marked), (1, true));
        store.set_read("3@lid").unwrap();
        assert_eq!(store.unread(), 0);
        // archived: out of the list, into its own
        store.describe_chat("3@lid", false, None, None, None, Some(true)).unwrap();
        assert_eq!(order(&store), ["1@lid", "2@lid"]);
        assert_eq!(store.archived(10).unwrap().into_iter().map(|c| c.id).collect::<Vec<_>>(), ["3@lid"]);
    }

    #[test]
    fn receipts_keep_each_persons_first_times() {
        let store = Store::in_memory().unwrap();
        store.add_receipt("g@g.us", "m1", "a@lid", status::DELIVERED, 100).unwrap();
        store.add_receipt("g@g.us", "m1", "a@lid", status::READ, 200).unwrap();
        store.add_receipt("g@g.us", "m1", "a@lid", status::DELIVERED, 300).unwrap(); // (again: kept)
        store.add_receipt("g@g.us", "m1", "b@lid", status::PLAYED, 150).unwrap();
        let got = store.receipts("g@g.us", "m1").unwrap();
        assert_eq!(got.len(), 2);
        let a = got.iter().find(|r| r.0 == "a@lid").unwrap();
        assert_eq!((a.2, a.3, a.4), (100, 200, 0));
        let b = got.iter().find(|r| r.0 == "b@lid").unwrap();
        assert_eq!((b.2, b.3, b.4), (150, 150, 150)); // played is read and got
        assert_eq!(store.readers("g@g.us", "m1").unwrap(), 2);
        assert_eq!(store.readers("g@g.us", "m2").unwrap(), 0);
    }

    #[test]
    fn status_posts_stay_out_of_the_chats_are_seen_and_go_after_a_day() {
        let store = Store::in_memory().unwrap();
        let poster = "7@lid";
        store.add_message(&message(STATUS_CHAT, "p1", poster, "Alice", false, 100, "old"), true, true).unwrap();
        store.add_message(&message(STATUS_CHAT, "p2", poster, "Alice", false, 200_000, "new"), true, true).unwrap();
        assert!(store.chats(10, "").unwrap().is_empty(), "a post is in no chat list");
        assert_eq!(store.unread(), 0);
        assert!(store.set_seen(STATUS_CHAT, "p2").unwrap());
        assert!(!store.set_seen(STATUS_CHAT, "p2").unwrap(), "seen once");
        assert_eq!(store.message(STATUS_CHAT, "p2").unwrap().unwrap().status, status::READ);
        store.forget_before(STATUS_CHAT, 1000).unwrap();
        assert!(store.message(STATUS_CHAT, "p1").unwrap().is_none());
        assert!(store.message(STATUS_CHAT, "p2").unwrap().is_some());
    }

    #[test]
    fn status_only_moves_forward() {
        let store = Store::in_memory().unwrap();
        let a = "1@lid";
        let mut m = message(a, "m1", "", "", true, 10, "hi");
        m.status = status::SENDING;
        store.add_message(&m, false, true).unwrap();
        assert!(store.set_status(a, "m1", status::SENT).unwrap());
        assert!(store.set_status(a, "m1", status::READ).unwrap());
        assert!(!store.set_status(a, "m1", status::DELIVERED).unwrap());
        assert_eq!(store.message(a, "m1").unwrap().unwrap().status, status::READ);
        // someone else's message has no status to move
        store.add_message(&message(a, "m2", a, "", false, 11, "x"), false, true).unwrap();
        assert!(!store.set_status(a, "m2", status::READ).unwrap());
    }

    #[test]
    fn edits_deletes_and_media() {
        let store = Store::in_memory().unwrap();
        let a = "1@lid";
        let mut m = message(a, "m1", a, "", false, 10, "Photo");
        m.kind = "image";
        m.raw = Some(b"bytes");
        store.add_message(&m, false, true).unwrap();
        assert_eq!(store.raw(a, "m1").unwrap().unwrap(), (Some(b"bytes".to_vec()), String::new()));
        store.set_media(a, "m1", "/tmp/x.jpg").unwrap();
        assert_eq!(store.message(a, "m1").unwrap().unwrap().media, "/tmp/x.jpg");
        assert!(store.edit_message(a, "m1", "Photo: edited").unwrap());
        assert!(!store.edit_message(a, "nope", "x").unwrap());
        // deleted for everyone: it stays, saying so, without what it held
        store.set_reaction(a, "m1", a, "👍").unwrap();
        assert!(store.revoke_message(a, "m1").unwrap());
        assert!(!store.revoke_message(a, "m1").unwrap());
        let left = store.message(a, "m1").unwrap().unwrap();
        assert_eq!((left.kind.as_str(), left.text.as_str()), ("deleted", "This message was deleted"));
        assert_eq!((left.media.as_str(), left.reactions.as_str(), left.edited), ("", "", false));
        assert_eq!(store.raw(a, "m1").unwrap().unwrap(), (None, String::new()));
        assert_eq!(store.chat(a).unwrap().unwrap().last, "Message deleted");
        // deleted for us alone: gone
        assert!(store.delete_message(a, "m1").unwrap());
        assert!(store.raw(a, "m1").unwrap().is_none());
    }

    #[test]
    fn an_answer_keeps_what_it_quotes_and_where_it_is() {
        let store = Store::in_memory().unwrap();
        let a = "1@lid";
        store.add_message(&message(a, "m1", a, "", false, 10, "you up?"), false, true).unwrap();
        let mut answer = message(a, "m2", "", "", true, 11, "yes");
        answer.quoted = "you up?";
        answer.quoted_id = "m1";
        store.add_message(&answer, false, true).unwrap();
        assert!(store.revoke_message(a, "m1").unwrap());
        let shown = store.message(a, "m2").unwrap().unwrap();
        assert_eq!((shown.quoted.as_str(), shown.quoted_id.as_str()), ("you up?", "m1"));
        assert!(store.revoke_message(a, "m2").unwrap());
        let shown = store.message(a, "m2").unwrap().unwrap();
        assert_eq!((shown.quoted.as_str(), shown.quoted_id.as_str()), ("", ""));
    }

    #[test]
    fn a_voters_latest_choice_counts() {
        let store = Store::in_memory().unwrap();
        store.add_message(&message("c@s.whatsapp.net", "p1", "", "", true, 10, "Poll: lunch?"), false, true).unwrap();
        assert!(store.set_vote("c@s.whatsapp.net", "p1", "a@lid", &[vec![1, 2]], 200).unwrap());
        // an older one arriving late changes nothing
        store.set_vote("c@s.whatsapp.net", "p1", "a@lid", &[vec![3]], 100).unwrap();
        store.set_vote("c@s.whatsapp.net", "p1", "", &[], 300).unwrap();
        let mut votes = store.votes("c@s.whatsapp.net", "p1").unwrap();
        votes.sort();
        assert_eq!(votes[0].0, "");
        assert_eq!(votes[0].1, "You");
        assert!(votes[0].2.is_empty());
        assert_eq!(votes[1].2, vec!["0102".to_string()]);
        assert!(!store.set_vote("c@s.whatsapp.net", "nope", "a@lid", &[], 1).unwrap());
    }

    #[test]
    fn reactions_gather_on_their_message() {
        let store = Store::in_memory().unwrap();
        let g = "9@g.us";
        store.add_message(&message(g, "m1", "", "", true, 10, "who's in?"), true, true).unwrap();
        assert!(store.set_reaction(g, "m1", "1@lid", "👍").unwrap());
        assert!(store.set_reaction(g, "m1", "2@lid", "👍").unwrap());
        assert!(store.set_reaction(g, "m1", "3@lid", "❤️").unwrap());
        assert_eq!(store.message(g, "m1").unwrap().unwrap().reactions, "👍 2 ❤️");
        // one changes theirs, one takes theirs back
        store.set_reaction(g, "m1", "2@lid", "❤️").unwrap();
        store.set_reaction(g, "m1", "1@lid", "").unwrap();
        assert_eq!(store.message(g, "m1").unwrap().unwrap().reactions, "❤️ 2");
        // ours, marked as ours
        assert_eq!(store.message(g, "m1").unwrap().unwrap().reacted, "");
        store.set_reaction(g, "m1", "", "🙏").unwrap();
        assert_eq!(store.message(g, "m1").unwrap().unwrap().reacted, "🙏");
        store.set_reaction(g, "m1", "", "").unwrap();
        // one to a message we don't hold is kept for when it comes, and says so
        assert!(!store.set_reaction(g, "later", "1@lid", "😂").unwrap());
        store.add_message(&message(g, "later", "", "", true, 11, "x"), true, false).unwrap();
        assert_eq!(store.message(g, "later").unwrap().unwrap().reactions, "😂");
        store.delete_message(g, "m1").unwrap();
        assert_eq!(store.messages(g, 0, 10).unwrap().len(), 1);
    }

    #[test]
    fn merging_two_ids_of_one_person() {
        let store = Store::in_memory().unwrap();
        let (pn, lid) = ("91@s.whatsapp.net", "7@lid");
        store.add_message(&message(pn, "old", pn, "", false, 10, "old"), false, false).unwrap();
        store.set_person(pn, Some("Alice"), None).unwrap();
        store.describe_chat(pn, false, None, Some(2), Some(-1), None).unwrap();
        store.add_message(&message(lid, "new", lid, "", false, 20, "new"), false, true).unwrap();
        store.merge_chat(pn, lid).unwrap();
        assert!(store.chat(pn).unwrap().is_none());
        let chat = store.chat(lid).unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.unread, chat.last.as_str(), chat.muted), ("Alice", 3, "new", true));
        assert_eq!(store.messages(lid, 0, 10).unwrap().len(), 2);
        assert_eq!(store.messages(lid, 0, 10).unwrap()[0].name, "Alice");
        // someone with no name at all goes by their number, once we know it
        store.add_message(&message("9@g.us", "g1", "55@lid", "", false, 30, "hi"), true, true).unwrap();
        assert_eq!(store.messages("9@g.us", 0, 10).unwrap()[0].name, "55");
        store.set_alias("1555@s.whatsapp.net", "55@lid").unwrap();
        assert_eq!(store.messages("9@g.us", 0, 10).unwrap()[0].name, "+1555");
        // merging something we never had only carries the name
        store.set_person("92@s.whatsapp.net", Some("Bo"), None).unwrap();
        store.merge_chat("92@s.whatsapp.net", "8@lid").unwrap();
        assert!(store.chat("8@lid").unwrap().is_none());
        assert_eq!(store.name_of("8@lid", "", false), "Bo");
    }

    #[test]
    fn a_mail_thread_keeps_its_labels_its_draft_and_a_draft_alone_lists_apart() {
        let store = Store::in_memory().unwrap();
        store.add_message(&message("t1", "m1", "alice@example.com", "Alice", false, 10, "Lunch?"), true, true).unwrap();
        store.set_labels("t1", &["Notes".into(), "Work/Clients".into()]).unwrap();
        store.set_draft("t1", true, "Friday then").unwrap();
        let chat = store.chat("t1").unwrap().unwrap();
        assert_eq!((chat.labels.as_slice(), chat.draft.as_str()), (&["Notes".to_string(), "Work/Clients".to_string()][..], "Friday then"));
        assert_eq!((store.unread_labelled("Work/Clients"), store.unread_labelled("Work")), (1, 0));
        store.set_draft("t2", true, "Hello").unwrap();
        store.describe_chat("t2", true, Some("Plans"), Some(0), None, Some(true)).unwrap();
        store.set_kind("t2", "mail-draft", false).unwrap();
        store.set_last("t2", 50, "Draft: Hello").unwrap();
        assert_eq!(store.chat("t2").unwrap().unwrap().last, "Draft: Hello");
        assert!(store.archived(10).unwrap().is_empty());
        assert_eq!(store.chats(10, "").unwrap().len(), 1);
        assert!(store.reread("t1", "m1", "Lunch on Friday?", b"{}").unwrap());
        assert_eq!(store.chat("t1").unwrap().unwrap().last, "Alice: Lunch on Friday?");
        assert!(!store.messages("t1", 0, 10).unwrap()[0].edited);
        store.set_last("t1", 99, "Draft: Friday then").unwrap();
        store.refresh_last("t1").unwrap();
        let chat = store.chat("t1").unwrap().unwrap();
        assert_eq!((chat.ts, chat.last.as_str()), (10, "Alice: Lunch on Friday?"));
    }

    #[test]
    fn replies_stay_under_their_message_and_count_apart() {
        let store = Store::in_memory().unwrap();
        store.quiet_groups();
        let c = "C1";
        store.add_message(&message(c, "100.1", "U1", "Alice", false, 100, "lunch?"), true, false).unwrap();
        store.set_person("U2", Some("Frank Brown"), None).unwrap();
        store.set_replies(c, "100.1", 2, 120, &["U2".into(), "U1".into()], Some(true)).unwrap();
        // a reply: in its replies, not in the chat, and never the chat's unread or last line
        assert!(store.add_reply(&message(c, "110.1", "U2", "Frank", false, 110, "yes"), "100.1", false, true, true).unwrap());
        assert!(!store.add_reply(&message(c, "110.1", "U2", "Frank", false, 110, "yes"), "100.1", false, true, true).unwrap());
        let chat = store.chat(c).unwrap().unwrap();
        assert_eq!((chat.unread, chat.last.as_str()), (0, "Alice: lunch?"));
        assert_eq!(store.messages(c, 0, 10).unwrap().iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["100.1"]);
        // one sent to the chat too: in both, and it counts there
        store.add_reply(&message(c, "120.1", "U1", "Alice", false, 120, "where?"), "100.1", true, true, true).unwrap();
        let shown = store.messages(c, 0, 10).unwrap();
        assert_eq!(shown.iter().map(|m| (m.id.as_str(), m.in_chat)).collect::<Vec<_>>(), [("100.1", false), ("120.1", true)]);
        assert_eq!(shown[1].parent, "100.1");
        assert_eq!(store.chat(c).unwrap().unwrap().unread, 1);
        let replies = store.replies(c, "100.1", 0, 10).unwrap();
        assert_eq!(replies.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["110.1", "120.1"]);
        assert_eq!(store.replies(c, "100.1", 115, 10).unwrap().len(), 1);
        assert_eq!(store.held_replies(c, "100.1"), 2);
        // the parent carries their summary, the repliers named
        let parent = store.message(c, "100.1").unwrap().unwrap();
        assert_eq!((parent.replies, parent.last_reply, parent.following, parent.unread_replies), (2, 120, true, 2));
        assert_eq!(parent.repliers, [("Frank Brown".to_string(), String::new()), ("~\u{202f}Alice".to_string(), String::new())]);
        assert_eq!(store.unread_replies(), (2, false));
        // read elsewhere; then ours reads them
        store.set_replies_mentioned(c, "100.1").unwrap();
        assert_eq!(store.unread_replies(), (2, true));
        store.set_replies_read(c, "100.1", "120.1", 0).unwrap();
        assert_eq!(store.unread_replies(), (0, false));
        assert_eq!(store.replies_of(c, "100.1").unwrap().read_ts, "120.1");
        store.add_reply(&message(c, "130.1", "U2", "Frank", false, 130, "at 1"), "100.1", false, true, true).unwrap();
        assert_eq!(store.unread_replies(), (1, false));
        store.add_reply(&message(c, "140.1", "", "", true, 140, "ok"), "100.1", false, true, true).unwrap();
        assert_eq!(store.unread_replies(), (0, false));
        // unfollowed ones don't count, and the followed list puts unread ones first
        store.add_message(&message(c, "200.1", "U1", "Alice", false, 200, "another"), true, false).unwrap();
        store.set_replies(c, "200.1", 1, 210, &["U1".into()], None).unwrap();
        store.add_reply(&message(c, "210.1", "U1", "Alice", false, 210, "x"), "200.1", false, true, true).unwrap();
        assert_eq!(store.unread_replies(), (0, false));
        assert_eq!(store.followed_replies(10).unwrap(), [("C1".to_string(), "100.1".to_string())]);
        store.set_following(c, "200.1", true).unwrap();
        store.add_reply(&message(c, "220.1", "U1", "Alice", false, 220, "y"), "200.1", false, true, true).unwrap();
        store.set_replies(c, "100.1", 4, 300, &["U2".into()], None).unwrap();
        let followed = store.followed_replies(10).unwrap();
        assert_eq!(followed.iter().map(|(_, p)| p.as_str()).collect::<Vec<_>>(), ["200.1", "100.1"]);
        assert_eq!(store.newest(c), Some(("200.1".to_string(), 200)));
        assert_eq!(store.newest_reply(c, "200.1"), Some(("220.1".to_string(), 220)));
        assert_eq!(store.oldest_in_chat(c), Some(("100.1".to_string(), 100)));
        store.set_following(c, "200.1", false).unwrap();
        assert_eq!(store.unread_replies(), (0, false));
        store.delete_chat(c).unwrap();
        assert!(store.replies_of(c, "100.1").is_none());
    }

    #[test]
    fn a_chats_unread_followed_replies_and_the_newest_of_them() {
        let store = Store::in_memory().unwrap();
        let c = "C1";
        store.add_message(&message(c, "100.1", "U1", "Alice", false, 100, "lunch?"), true, false).unwrap();
        store.add_message(&message(c, "200.1", "U1", "Alice", false, 200, "plans?"), true, false).unwrap();
        assert_eq!(store.unread_replies_in(c), (0, None));
        store.set_following(c, "100.1", true).unwrap();
        store.set_following(c, "200.1", true).unwrap();
        store.add_reply(&message(c, "150.1", "U2", "Frank", false, 150, "yes"), "100.1", false, true, true).unwrap();
        store.add_reply(&message(c, "250.1", "U2", "Frank", false, 250, "at 1"), "200.1", false, true, true).unwrap();
        store.add_reply(&message(c, "260.1", "U3", "Mei", false, 260, "me too"), "100.1", false, true, true).unwrap();
        assert_eq!(store.unread_replies_in(c), (3, Some(("100.1".to_string(), "260.1".to_string(), 260))));
        store.set_replies_read(c, "100.1", "260.1", 0).unwrap();
        assert_eq!(store.unread_replies_in(c), (1, Some(("200.1".to_string(), "250.1".to_string(), 250))));
        store.set_following(c, "200.1", false).unwrap();
        assert_eq!(store.unread_replies_in(c), (0, None));
    }

    #[test]
    fn a_list_given_whole_replaces_what_was_held() {
        let store = Store::in_memory().unwrap();
        for (id, ts) in [("Dr1", 10), ("Dr2", 20)] {
            store.add_message(&message("~scheduled", id, "U_ME", "", true, ts, "later"), true, false).unwrap();
        }
        assert!(store.rewrite("~scheduled", "Dr2", 30, "much later", b"{}").unwrap());
        let row = store.message("~scheduled", "Dr2").unwrap().unwrap();
        assert_eq!((row.ts, row.text.as_str(), row.edited), (30, "much later", false));
        assert_eq!(store.keep_only("~scheduled", &["Dr2".to_string()]).unwrap(), ["Dr1"]);
        assert_eq!(store.messages("~scheduled", 0, 10).unwrap().len(), 1);
    }

    #[test]
    fn a_chats_person_company_and_members_and_a_loud_group() {
        let store = Store::in_memory().unwrap();
        store.quiet_groups();
        store.add_message(&message("D1", "1.0", "U1", "", false, 10, "hi"), false, false).unwrap();
        store.set_details("D1", Some("U1"), Some("Acme"), None).unwrap();
        store.add_message(&message("C1", "1.0", "U1", "", false, 10, "hi"), true, true).unwrap();
        store.set_details("C1", None, None, Some(42)).unwrap();
        let (dm, channel) = (store.chat("D1").unwrap().unwrap(), store.chat("C1").unwrap().unwrap());
        assert_eq!((dm.person.as_str(), dm.org.as_str(), dm.members), ("U1", "Acme", 0));
        assert_eq!((channel.person.as_str(), channel.members, channel.loud), ("", 42, false));
        assert_eq!(store.unread(), 0);
        store.set_loud("C1", true).unwrap();
        assert_eq!(store.unread(), 1);
        assert!(store.chat("C1").unwrap().unwrap().loud);
        store.set_mention("C1", true).unwrap();
        store.set_loud("C1", false).unwrap();
        assert_eq!(store.unread(), 1);
        store.set_mention("C1", false).unwrap();
        assert_eq!((store.unread(), store.chat("C1").unwrap().unwrap().unread), (0, 1));
        // a search's rows have them too
        store.set_person("U9", Some("Zed"), None).unwrap();
        assert_eq!(store.chats(10, "zed").unwrap()[0].person, "");
    }

    #[test]
    fn the_first_store_is_carried_over() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE chats (id TEXT PRIMARY KEY, name TEXT NOT NULL DEFAULT '', push_name TEXT NOT NULL DEFAULT '',
                is_group INTEGER NOT NULL DEFAULT 0, unread INTEGER NOT NULL DEFAULT 0, last_ts INTEGER NOT NULL DEFAULT 0,
                last_text TEXT NOT NULL DEFAULT '', muted_until INTEGER NOT NULL DEFAULT 0, archived INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE messages (chat TEXT NOT NULL, id TEXT NOT NULL, sender TEXT NOT NULL, sender_name TEXT NOT NULL,
                from_me INTEGER NOT NULL, ts INTEGER NOT NULL, kind TEXT NOT NULL, text TEXT NOT NULL,
                PRIMARY KEY (chat, id)) WITHOUT ROWID;
             INSERT INTO chats (id, push_name, unread, last_ts, last_text) VALUES ('1@lid', 'Judy', 1, 5, 'you up?');
             INSERT INTO chats (id, name, is_group, last_ts) VALUES ('9@g.us', 'Family', 1, 4);
             INSERT INTO messages VALUES ('1@lid', 'm', '1@lid', 'Judy', 0, 5, 'text', 'you up?');",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let chats = store.chats(10, "").unwrap();
        assert_eq!(chats.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["~\u{202f}Judy", "Family"]);
        let shown = store.messages("1@lid", 0, 10).unwrap();
        assert_eq!((shown[0].name.as_str(), shown[0].status), ("~\u{202f}Judy", status::SENT));
    }
}
