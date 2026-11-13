//! What a service knows, on disk: its chats, their messages, and people's names. The
//! daemon keeps the connection; history lives here, so nothing has to stay in memory to be
//! shown later.

use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use zbus::zvariant::{SerializeDict, Type};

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
    /// The name they gave themselves ("~ Asha"), where the title is something else (their
    /// number): what WhatsApp shows beside it. Empty otherwise.
    pub about: String,
    /// Kept at the top of the list.
    pub pinned: bool,
    /// Marked unread by hand (shown as a dot, where there is no count).
    pub marked: bool,
    /// Something unread there names you, or answers you: shown as "@", and counted even
    /// while the chat is muted.
    pub mentioned: bool,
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
    /// The message this one answers, as one line; empty for none.
    pub quoted: String,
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
    /// The people its text names, as they now read in it ("@Asha"; "@all" for everyone in
    /// a group), to be set apart; and in the same order, whom each means (a person's or a
    /// group's id; empty for everyone).
    pub mentions: Vec<String>,
    pub mention_ids: Vec<String>,
    /// It names you (or everyone, in a group).
    pub for_you: bool,
}

/// How far one of our own messages has got.
pub mod status {
    #[allow(dead_code)] // what the shell shows before a send returns
    pub const SENDING: u32 = 0;
    pub const SENT: u32 = 1;
    pub const DELIVERED: u32 = 2;
    pub const READ: u32 = 3;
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
    /// "contact", "poll", "call".
    pub kind: &'a str,
    pub text: &'a str,
    pub quoted: &'a str,
    pub status: u32,
    /// The service's own encoding of the message, kept for media that can be fetched later.
    pub raw: Option<&'a [u8]>,
}

pub struct Store {
    db: Mutex<Connection>,
}

const VERSION: i32 = 6;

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
    mentioned   INTEGER NOT NULL DEFAULT 0  -- something unread names you or answers you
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
    status      INTEGER NOT NULL DEFAULT 1,
    raw         BLOB,
    media       TEXT NOT NULL DEFAULT '',
    edited      INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, id)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS messages_by_time ON messages (chat, ts);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS reactions (
    chat        TEXT NOT NULL,
    message     TEXT NOT NULL,
    sender      TEXT NOT NULL,             -- '' for ours
    emoji       TEXT NOT NULL,
    PRIMARY KEY (chat, message, sender)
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
        COALESCE(NULLIF(c.name, ''), NULLIF(p.name, ''), NULLIF(p.push_name, ''), c.id), c.pinned > 0, c.marked, c.mentioned
     FROM chats c LEFT JOIN people p ON p.id = c.id"
);

/// What to call someone, as WhatsApp does. As a chat's title: the name you saved for them,
/// else their number, else the name they gave themselves, marked as theirs ("~ Asha").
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
        if version != VERSION {
            db.pragma_update(None, "user_version", VERSION)?;
        }
        Ok(Self { db: Mutex::new(db) })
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
            "INSERT INTO messages (chat, id, sender, sender_name, from_me, ts, kind, text, quoted, status, raw)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) ON CONFLICT DO NOTHING",
            params![m.chat, m.id, m.sender, m.sender_name, m.from_me, m.ts, m.kind, m.text, m.quoted, m.status, m.raw],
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
        let line = Self::last_line(&db, m, is_group);
        db.execute(
            "UPDATE chats SET last_ts = ?2, last_text = ?3 WHERE id = ?1 AND last_ts <= ?2",
            params![m.chat, m.ts, line],
        )?;
        if live {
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
            "UPDATE messages SET kind = 'deleted', quoted = '', raw = NULL, media = '', edited = 0,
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

    /// The message was deleted from our own devices: gone altogether. True if we had it.
    /// The chat's last line follows when it was the last.
    pub fn delete_message(&self, chat: &str, id: &str) -> Result<bool> {
        let db = self.db.lock().unwrap();
        let gone = db.execute("DELETE FROM messages WHERE chat = ?1 AND id = ?2", params![chat, id])? > 0;
        db.execute("DELETE FROM reactions WHERE chat = ?1 AND message = ?2", params![chat, id])?;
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

    /// The archived chats, most recent first.
    pub fn archived(&self, limit: u32) -> Result<Vec<Chat>> {
        let db = self.db.lock().unwrap();
        let me = Self::me(&db);
        let sql = format!("{CHAT} WHERE c.last_ts > 0 AND c.archived = 1 ORDER BY c.last_ts DESC LIMIT ?2");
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
            tx.execute(
                "UPDATE chats SET
                    unread = unread + (SELECT unread FROM chats WHERE id = ?1),
                    last_text = CASE WHEN last_ts >= (SELECT last_ts FROM chats WHERE id = ?1) THEN last_text
                                ELSE (SELECT last_text FROM chats WHERE id = ?1) END,
                    last_ts = MAX(last_ts, (SELECT last_ts FROM chats WHERE id = ?1)),
                    muted_until = CASE WHEN muted_until != 0 THEN muted_until
                                  ELSE (SELECT muted_until FROM chats WHERE id = ?1) END,
                    archived = MAX(archived, (SELECT archived FROM chats WHERE id = ?1))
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

    /// Chats with something unread, as WhatsApp counts them: neither muted nor archived,
    /// and with messages here to read. One that names you counts even muted.
    pub fn unread(&self) -> u32 {
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT COUNT(*) FROM chats
             WHERE (unread > 0 OR marked) AND last_ts > 0 AND archived = 0
                AND (mentioned OR NOT (muted_until < 0 OR muted_until > ?1))",
            params![now_ms()],
            |row| row.get(0),
        )
        .unwrap_or(0)
    }

    /// Something unread in `chat` names you or answers you.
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
             SELECT p.id, '', {}, 0, 0, 0, '', 0, 0, p.name, 0, 0, 0 FROM people p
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
            ..Shown::default()
        })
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
        " FROM messages m"
    );

    /// The `limit` messages up to `before` (s; 0 for the newest), oldest first. A page
    /// ends on a second that the next one starts with: ask from the oldest shown, and
    /// skip the ones already had.
    pub fn messages(&self, chat: &str, before: i64, limit: u32) -> Result<Vec<Shown>> {
        let db = self.db.lock().unwrap();
        let me = Self::me(&db);
        let before = if before <= 0 { i64::MAX } else { before };
        let sql = format!("{} WHERE m.chat = ?1 AND m.ts <= ?2 ORDER BY m.ts DESC, m.id DESC LIMIT ?3", Self::SHOWN);
        let mut query = db.prepare_cached(&sql)?;
        let rows = query.query_map(params![chat, before, limit], Self::shown)?;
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
        }
        Ok(shown)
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
        db.execute_batch("DELETE FROM messages; DELETE FROM reactions; DELETE FROM chats; DELETE FROM people; DELETE FROM meta;")?;
        Ok(())
    }

    /// How many messages of a chat we hold, and the oldest as (id, from me, time).
    pub fn oldest(&self, chat: &str) -> Result<(u32, Option<(String, bool, i64)>)> {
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
        assert_eq!(fallback_name("919999@s.whatsapp.net"), "+919999");
        assert_eq!(phone("919876543210@s.whatsapp.net"), "+91 98765 43210");
        assert_eq!(phone("4915112345678"), "+4915112345678");
    }

    #[test]
    fn names_as_whatsapp_gives_them() {
        // saved name; else the number; else their own name, marked; a member's own name before the number
        assert_eq!(title("Asha Rao", "asha_99", "919876543210@s.whatsapp.net", "5@lid", false, false), "Asha Rao");
        assert_eq!(title("", "asha_99", "919876543210@s.whatsapp.net", "5@lid", false, false), "+91 98765 43210");
        assert_eq!(title("", "asha_99", "919876543210@s.whatsapp.net", "5@lid", true, false), "~\u{202f}asha_99");
        assert_eq!(title("", "asha_99", "", "5@lid", false, false), "~\u{202f}asha_99");
        assert_eq!(title("", "", "", "5@lid", false, false), "5");
        assert_eq!(title("Me", "", "", "5@lid", false, true), "Me (You)");
        assert_eq!(title("", "", "", "5@lid", false, true), "You");

        let store = Store::in_memory().unwrap();
        store.set_meta("account", "+919000000001").unwrap();
        store.add_message(&message("5@lid", "m1", "5@lid", "asha_99", false, 10, "hi"), false, true).unwrap();
        store.set_person("919876543210@s.whatsapp.net", None, None).unwrap();
        store.set_alias("919876543210@s.whatsapp.net", "5@lid").unwrap();
        let chat = store.chat("5@lid").unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.about.as_str()), ("+91 98765 43210", "~\u{202f}asha_99"));
        // a name saved under their other id still names them
        store.set_person("919876543210@s.whatsapp.net", Some("Asha Rao"), None).unwrap();
        let chat = store.chat("5@lid").unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.about.as_str()), ("Asha Rao", ""));
        // yourself
        store.add_message(&message("919000000001@s.whatsapp.net", "m2", "", "", true, 11, "note"), false, true).unwrap();
        assert_eq!(store.chat("919000000001@s.whatsapp.net").unwrap().unwrap().name, "You");
        assert_eq!(fallback_name("919999:3@s.whatsapp.net"), "+919999");
        assert_eq!(fallback_name("1234@lid"), "1234");
    }

    #[test]
    fn unread_counts_and_resets() {
        let store = Store::in_memory().unwrap();
        let a = "1@lid";
        assert!(store.add_message(&message(a, "m1", a, "Asha", false, 10, "hi"), false, true).unwrap());
        assert!(store.add_message(&message(a, "m2", a, "Asha", false, 11, "there"), false, true).unwrap());
        // the same message again changes nothing
        assert!(!store.add_message(&message(a, "m2", a, "Asha", false, 11, "there"), false, true).unwrap());
        assert_eq!(store.unread(), 1); // chats, not messages
        let chat = store.chat(a).unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.unread, chat.last.as_str(), chat.ts), ("~\u{202f}Asha", 2, "there", 11));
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
        store.add_message(&message(g, "m1", "5@lid", "asha_99", false, 10, "hello all"), true, true).unwrap();
        assert_eq!(store.chat(g).unwrap().unwrap().last, "asha_99: hello all");
        store.set_person("5@lid", Some("Asha Rao"), None).unwrap();
        store.add_message(&message(g, "m2", "5@lid", "asha_99", false, 11, "again"), true, true).unwrap();
        let chat = store.chat(g).unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.last.as_str(), chat.group), ("Family", "Asha: again", true));
        assert_eq!(store.messages(g, 0, 10).unwrap()[0].name, "Asha Rao");
        assert_eq!(store.name_of("5@lid", "", true), "Asha Rao");
        // a person's name never lands on a chat row, and an empty name changes nothing
        store.set_person("5@lid", Some(""), Some("")).unwrap();
        assert_eq!(store.name_of("5@lid", "", true), "Asha Rao");
        assert_eq!(store.chats(10, "fam").unwrap().len(), 1);
        assert_eq!(store.chats(10, "zzz").unwrap().len(), 0);
        assert_eq!(store.chats(10, "%").unwrap().len(), 0);
        // a search also finds who there is no chat with yet, once, under the id they're kept by
        store.set_person("77@lid", Some("Asha Mehta"), None).unwrap();
        store.set_person("9177@s.whatsapp.net", Some("Asha Mehta"), None).unwrap();
        store.merge_chat("9177@s.whatsapp.net", "77@lid").unwrap();
        let found = store.chats(10, "asha").unwrap();
        assert_eq!(found.iter().map(|c| (c.id.as_str(), c.ts)).collect::<Vec<_>>(), [("77@lid", 0), ("5@lid", 0)]);
        assert_eq!(store.chats(10, "").unwrap().len(), 1);
    }

    #[test]
    fn mentions_read_as_names() {
        let store = Store::in_memory().unwrap();
        store.set_meta("account", "+919000000001").unwrap();
        store.set_meta("lid", "555000000000001").unwrap();
        store.set_person("111222333444555@lid", Some("Asha"), None).unwrap();
        store.set_person("222333444555666@lid", None, Some("Ravi")).unwrap();
        store.set_person("919876543210@s.whatsapp.net", None, None).unwrap();
        store.set_alias("919876543210@s.whatsapp.net", "333444555666777@lid").unwrap();
        let text = "@111222333444555 and @222333444555666, @333444555666777 @919811111111 \
                    @555000000000001 @919000000001 @999888777666555 a@12345678";
        let chat = "1@g.us";
        store.add_message(&message(chat, "m", "111222333444555@lid", "", false, 10, text), true, true).unwrap();
        let shown = store.message(chat, "m").unwrap().unwrap();
        assert_eq!(
            shown.text,
            "@Asha and @~\u{202f}Ravi, @+91 98765 43210 @+91 98111 11111 @You @You @999888777666555 a@12345678"
        );
        assert_eq!(shown.mentions.len(), 7);
        assert!(store.chat(chat).unwrap().unwrap().last.contains("@Asha"));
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
        store.set_person(pn, Some("Asha"), None).unwrap();
        store.describe_chat(pn, false, None, Some(2), Some(-1), None).unwrap();
        store.add_message(&message(lid, "new", lid, "", false, 20, "new"), false, true).unwrap();
        store.merge_chat(pn, lid).unwrap();
        assert!(store.chat(pn).unwrap().is_none());
        let chat = store.chat(lid).unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.unread, chat.last.as_str(), chat.muted), ("Asha", 3, "new", true));
        assert_eq!(store.messages(lid, 0, 10).unwrap().len(), 2);
        assert_eq!(store.messages(lid, 0, 10).unwrap()[0].name, "Asha");
        // someone with no name at all goes by their number, once we know it
        store.add_message(&message("9@g.us", "g1", "55@lid", "", false, 30, "hi"), true, true).unwrap();
        assert_eq!(store.messages("9@g.us", 0, 10).unwrap()[0].name, "55");
        store.set_alias("9155@s.whatsapp.net", "55@lid").unwrap();
        assert_eq!(store.messages("9@g.us", 0, 10).unwrap()[0].name, "+9155");
        // merging something we never had only carries the name
        store.set_person("92@s.whatsapp.net", Some("Bo"), None).unwrap();
        store.merge_chat("92@s.whatsapp.net", "8@lid").unwrap();
        assert!(store.chat("8@lid").unwrap().is_none());
        assert_eq!(store.name_of("8@lid", "", false), "Bo");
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
             INSERT INTO chats (id, push_name, unread, last_ts, last_text) VALUES ('1@lid', 'Judy', 1, 5, 'uth gaye?');
             INSERT INTO chats (id, name, is_group, last_ts) VALUES ('9@g.us', 'Family', 1, 4);
             INSERT INTO messages VALUES ('1@lid', 'm', '1@lid', 'Judy', 0, 5, 'text', 'uth gaye?');",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let chats = store.chats(10, "").unwrap();
        assert_eq!(chats.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["~\u{202f}Judy", "Family"]);
        let shown = store.messages("1@lid", 0, 10).unwrap();
        assert_eq!((shown[0].name.as_str(), shown[0].status), ("~\u{202f}Judy", status::SENT));
    }
}
