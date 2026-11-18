# inbox: the bridge to the inbox daemons

Facts the code can't show. The daemons are src/mars-inbox (`org.mars.Inbox.<Service>` on the
session bus, object `/org/mars/Inbox`, interface `org.mars.Inbox1`, separate processes). The
spec is today's `panels/inbox/` in mars-shell; the UI reaches the daemons only through core.

## The gate (bridge.rs)

- `bridge::READ` is the dev host's READ_ONLY list less Media, Stream and ViewingTopic: those read
  the account but write files into the daemon's cache, or change which forum topic it fetches.
  Gmail's Attachment and Original also write into its cache, so they stay out of READ too.
- Everything else only in a core that may act (`--allow inbox`, or not observing), never a dev
  core: a dev core never downloads into your data, sends, marks read, asks the phone for more
  history (MoreHistory) or tells the daemon a chat is on screen (Viewing).
- Every method of mars-inbox's bus.rs the shell calls is typed in `bridge::call_json` (reads)
  and `acting_call_json` / `told_call_json` (the rest). Any other method answers `failed`
  ("isn't a method core calls"), and an `inbox.*` command core doesn't know `unavailable`.
- The formatted reads (`inbox.search`, `message_info`, `starred`, `chat_info`, `place_search`)
  and `inbox.folders/*` call only gate reads, so a dev core answers them.
- Every call goes with NoAutoStart: asking never starts a daemon.
- Each method is typed in `bridge::call_json` from mars-inbox's bus.rs, so the passthrough
  (`inbox.call_method`) can only make calls of those shapes. A failed call answers with the
  remote error's message without its name, as client.py says it.
- The Demo stand-in (`org.mars.Inbox.Demo`, mars-shell's dev/fake_inbox.py) is left out in the
  live profile only.

## Acting (acting.rs; chat/thread.py, chats.py, apps/whatsapp/status.py)

- The thread's own calls go out as Python's Thread makes them: MarkRead as the newest is seen
  while attended, MoreHistory when the daemon has no more, Viewing(chat) as an attended chat
  opens and every 20 s while it stays attended, Viewing("") when attention goes or the last topic
  of an open chat closes (unless another open chat of that service is still viewed).
- `inbox.send` into an open chat whose first page is here puts your message in at once as
  `sending-N` (status 0, `as_sent`), as thread.py's expect(); SendText's answer names it, and the
  daemon's Message with that id (or, before the answer, the oldest expected with the same words,
  `@~ ` read as `@`) takes its place under the daemon's id. Not sent: it stays, marked failed
  (status 9), and the `failed` reply carries `detail.message` (its id). Python dropped it when the
  words went back into an empty field; core can't see the field, so the ui drops it
  (`inbox.drop_unsent`) when it puts the words back. `inbox.send_again` sends its words again.
- `inbox.reply` (Gmail's Reply) shows at once the same way, as a `sending-N` of kind "mail" that
  keeps `everyone` and `files`, so `send_again` repeats the same reply. The daemon's copy of a
  reply carries the quoted original below the words, so it is matched by id alone: a Message
  that comes before the answer stays, and the placeholder goes once the answer names it.
- Mentions come as `[{name, id}]`; the words go out with each name as `@` and the id's digits,
  longest name first, as compose.py `as_sent`. "all" stays as typed.
- `inbox.typing`: the daemon is told "typing" at most every 8 s (compose.py TYPING_EVERY_S) and
  "" 5 s after the last one (TYPING_IDLE_S), or when the ui says "" (only if it was told).
  Sending ends it without telling, as Python did. The ui should tell it on every key: core
  can't see keys.
- `inbox.fetch {message, open}` (MediaAsked) shows "Fetching…" in the stamp and, for a
  picture, `progress` ("0%", then the daemon's Progress) until it answers, as thread.py
  fetch_media; a picture or a voice note then shows the file; with `open` anything else is
  opened through `spawn.open` (so it needs `--allow spawn` too).
- `inbox.attachment` and `inbox.original` open the file the daemon answers through `spawn.open`
  (an attachment is fetched on first ask; the original is an .html file for the browser).
- `inbox.choose_file` / `inbox.pick_file {purpose}` open the portal's FileChooser (OpenFile,
  answered by the Request's Response signal); acting, since it puts a dialog on the screen.
- `inbox.account_add {unit}` is `systemctl --user reset-failed`, then `enable --now`
  `mars-inbox@UNIT.service`; `account_remove {name}` asks the daemon to Logout (at most 8 s,
  only when connected), then `disable --now` (accounts.py, accounts_page.py).
- Gmail has no phone to link: its daemon waits in State "sign-in" (the address last used in
  PairingCode, the row's `hint`) for `inbox.account_sign_in` (SignIn, an app password). cmdlog's
  SECRETS hide that password and `account_password`'s, and `call_method`'s arguments for any
  method named for a password or a sign-in.
- Several accounts of one app: the first is the unit `mars-inbox@whatsapp` and the service
  `WhatsApp`, the next `whatsapp2` and `WhatsApp2` (the daemon names its bus after its unit).
  `look::app_of` reads the number off, so a second account looks and acts as its app; a unit
  is always its service's name in lower case. Each app stays addable, as its next free unit.
- `inbox.accounts` (account_rows.rs; accounts_page.py): rebuilt on every service change and verb.
  "Starting…" for an added unit lasts until its daemon shows up or 30 s; a failure stands on the row
  (key: unit, or the account's name) until the next try. The scan code's modules come from
  `qrencode` once per code. `installed` is `~/.local/bin/mars-inbox` existing.
- `inbox.copy_media` (copy.rs; viewer.py copy): `wl-copy --type MIME` fed the file from the open
  chat's message; video copies its file URI as `text/uri-list`. Python put the decoded picture on
  the clipboard; the type comes from the file's extension here.
- `inbox.view_status` only for a post of someone else's not yet seen (Python's viewer checks the
  same); `inbox.mute_status` changes the strip once the daemon said yes.

## A message as the bubble shows it (bubble.rs, markup.rs; chat/bubble.py, cards.py, poll.py)

- Each row of a conversation carries the fields bubble.py works out (INTERFACE 3.24), kept with
  the bubble and worked out again when its message or status changes.
- `rich` is Qt StyledText, written from look.markup's rules. StyledText isn't Pango: `<span>`
  doesn't exist (a quote's bar is `<font color="#73808080">`, a name `<a href="mention:N"><b>`,
  code `<code>`, which StyledText draws in the body font: it can't draw an inline monospace,
  `<font face>` is ignored and `<pre>` breaks the line), and it folds every run of whitespace,
  a line break included. So a line break is `<br>` and every space that isn't a single ASCII
  space after a word is a character reference, which StyledText keeps as it is.
- The Pango check that turns crossed marks plain (look.py `parses`) is a nesting check of the
  tags made; character references GLib makes from control characters parse fine in Pango.
- `\d` (one-time codes) is Unicode's Nd, the regex crate's `\d`; `\w` is look.rs `word`.
- A document whose name has no extension says its type as Gio does: the first `<comment>` of
  `/usr/share/mime/TYPE.xml`, else "TYPE type".

## Mail (mail.rs)

- A chat of kind "mail" is a Gmail thread; each of its rows carries a `mail` object beside the
  bubble's fields. Its `rich` is the daemon's `html` as it comes (the daemon already cut it down
  to the tags Qt's RichText draws), else the plain text escaped, links made links and line
  breaks `<br>`, without the chat marks: a `*` in a mail is a star.
- `to` and `cc` name people as the head of a mail does: the name of each "Name <address>", the
  address where there is no name, and "me" for the service's `Account` (the signed-in address,
  in any case), read as the chat opens.
- `when` is the moment as a photo's (day, month, year, time), not a "Yesterday": shown fields are
  kept with the bubble and not worked out again at midnight.
- An attachment's `glyph` is the code point the ui's document card draws for the same
  `doc_kind` (bubble.rs `kind_of`); `index` is its place in the daemon's list, which `Attachment`
  takes.

## Maps (places.rs; chat/map.py)

A place sent without a picture gets OSM tiles at zoom 16, drawn at 128 px, around it for a
300x150 card (`map_tiles`: those on disk). Kept in `~/.cache/mars/maps` (the user's cache, also
from a dev core: `options::user_dir`). A core that may act downloads with curl, two at a time,
map.py's user agent; a 403 or 429 stops asking for 10 min, a tile that didn't come is asked again
after a minute. A dev core only looks on disk. Python asked only once the card scrolled into sight;
here every place of a loaded page asks. `MARS_CORE_MAP_TILES` points tests at a fake server, as
`MARS_CORE_NOMINATIM` does for `inbox.place_search` (placeform.py's query and parsing).

## Topics and commands (the protocol)

- `inbox.services` (list), `inbox.bar`, `inbox.call` (state): client.py's Service/Services and
  the bar's `Feed.view()`. A state topic drops null keys, so "no call" is `{"on": false}`.
- `inbox.overview` {summary, empty, views, status_services}: the peek's header line and empty
  text, the switcher's views with their unread counts.
- `inbox.recent`: each connected service's latest 40 chats, for the launcher (bar.py). Asked
  as a service connects, and 3 s after ChatChanged or History.
- `inbox.chats/peek` and `inbox.chats/VIEW[/LIMIT[/archived|/search/Q|/folder/N]]` (VIEW: you,
  all, or a service), while followed. A search that strips to nothing and folder 0 are the
  plain list, as in window.py.
- `inbox.thread/SERVICE/CHAT` (list) and `inbox.chat/SERVICE/CHAT` (state), while followed;
  either opens the conversation. `inbox.thread/SERVICE/CHAT/N` is a forum topic's messages alone
  (day lines only over days with some), telling the daemon ViewingTopic(chat, N), and 0 once no
  topic of that chat is followed (topics.py).
- Accounts hidden from All (`inbox.show_in_all`, hidden_in_all.rs) leave `inbox.chats/all/...`
  only; For you and their own view keep them. The set is kept in
  `~/.local/state/mars/inbox.json` (`hidden_in_all`); a dev core changes it in memory only.
- `inbox.folders/SERVICE`: Telegram's folders ("All" first, key 0; empty without folders),
  asked as it opens, as folders.py did.
- `inbox.status`: the Status strip, loaded while the window ("messages") shows, its times said
  again every 60 s.
- Events `inbox`: `inbox.signal {service, name, args}` for every signal. Open (a notification
  was clicked) also goes to the UI as `ui.open {panel: "inbox", args: [service, chat]}`, as the
  bar's Feed does.
- Commands: `inbox.more {service, chat}`, `inbox.reload {topic}`, `inbox.attend {service, chat,
  attended, bottom}`, `inbox.call_method {service, method, args}`, the formatted reads, and the
  acting ones (INTERFACE 3.24 lists them), each answering `{result}` unless it names its answer
  (`{answer}`, `{link}`, `{path}`, `{rows}`, `{sections}`, `{places}`).

## Daemons and their properties

- Which run: ListNames once, then NameOwnerChanged (arg0namespace `org.mars.Inbox`). What each
  says: GetAll, then PropertiesChanged. GetAll's answer replaces what came before it (client.py
  `on_all`). A generation number drops a GetAll answer for an earlier owner of the name.
- `inbox.recent` lists services by name; Python's dict had them in the order their GetAll
  answers came. Only the order of services differs.
- `Unread` is Python's `int()`: a float is cut toward zero.

## Chat lists (chats.rs, chat_lists.rs; chats.py, panel.py, window.py, switcher.py)

- `ChatList` keeps two orders, as the widget does: as shown, and as its dict made them
  (`made_order`, show()'s order then new ones at the end). The made order decides ties and
  which row a full peek lets go (the first of the oldest).
- `update()` answers false when the list must be asked again: a chat pinned or unpinned, or a
  sectioned list (For you).
- While a list waits for answers, ChatChanged also updates the rows already gathered, so the
  slowest service's answer can't put back what the others' older answers said.
- A list that couldn't be had counts as empty: the other services still show.
- For you reloads 0.4 s after a change it takes (window.py `reload_soon`); a folder does too,
  since its rules may take a chat in or out.
- `Service::shown_name`: Python compares apps by identity, and makes an unknown app anew each
  time, so an unknown app never has twins. Twins show as "WhatsApp · <account>" in the
  switcher, the bar's tooltip and `inbox.call`'s `service_name`. Services.get finds a view's
  service by name in any case.

## Text and time (look.rs; look.py, more.py, whatsapp/status.py, apps.py)

Python's mark regexes lean on look-arounds the `regex` crate lacks, so `unmark` matches the
marks by hand the way the backtracking engine finds them: `re.sub(rf"(?<![\w{m}]){m}(?=\S)
([^{m}\n]+?)(?<=\S){m}(?![\w{m}])", r"\1", s)`. The first mark or line break after an opening
ends its inside. `\w` and `\s` are Python's (`unicode::alnum` and `_`, `py::space`, which also
takes U+001C..U+001F). Links keep their marks.

## One conversation (thread.rs, conversations.rs; chat/thread.py, more.py)

- The first page is the newest 40 (ListMessages). Older pages go in above, only ids not here
  yet; the day line the old top carried goes when the page ends on its day. An older page with
  nothing new means the start of what the daemon holds.
- A day line where a day starts, measured against the message placed before it as it was then.
  A "run" when the same sender wrote within 300 s. A plain photo or video with nothing of its
  own beside it joins the album the one before began, drawn in that one's grid.
- A message that comes again (an edit, its photo fetched) is the same row, changed, its album
  undone and drawn again. A poll whose only change is its counts stays the same poll. One
  deleted goes; its day line stays (as in Python).
- `made` tells bubbles of one id apart: Python compares the objects, so a fetched photo only
  lands in the bubble it was asked for.
- The unread line ("3 unread messages") sits over the first unread message of theirs as the
  chat opens. `attended` and `stuck` start true as a chat opens, as in Python.
- Photos, stickers and GIFs not here are fetched by themselves, two at a time, the newest first.
  Ones that couldn't come are never asked again, also across a reopening (Python's set lives as
  long as the Thread).
- MoreHistory is queued when the daemon has no more (the phone may); the History signal lets
  more be asked again, and an empty list opens again.
- Typing/recording is taken back after 25 s, or when a message of theirs comes; with one
  doing and a message from someone else, that one is taken back too (more.py's About).
- A chat GetChat doesn't know is opened as itself (name: the id before `@`, a group if it ends
  in `@g.us`), as open_mentioned does.
- The chat state's `calls`: an app with calls, in a chat that isn't a group.
- A ChatChanged of an open chat asks its pins 400 ms later, once (thread.py PINS_WAIT_MS),
  however often it changes meanwhile.

## WhatsApp Status (status.rs; apps/whatsapp/status.py)

The day's posts are the messages of `status@broadcast` (ListMessages for 400, then its Message
and Deleted signals), with MutedStatuses and each poster's name and picture from GetChat, asked
once a person. A post lasts 24 h. A post's status below 3 (read) is unseen. people(): yours
first (one per service), then whoever has something unseen, the latest first, then the rest;
whoever is muted last. Posts tie-break by id, then by the order they came (Python's dict).

## Goldens and side-by-side probes

All run from `core/` with `python3 -I`. The goldens run the real Python on made-up data (GTK
classes on a broadway display of the script's own, `goldens/broadway.py`) and write
`goldens/<name>.jsonl`:

- `make_inbox.py`: Services, Service and `Feed.view()` over made-up properties.
- `make_inbox_chats.py`: ChatList (peek: 7 rows newest first; window: pinned first; sectioned),
  `InboxWindow.on_chats`, the peek's fill/why_empty/show_summary, `Switcher.choices`. Services
  are kept by name there, as core has them.
- `make_inbox_look.py`: the text and time rules at a fixed "now" in several zones; look.markup
  (with mentions; the StyledText of `goldens/styled_text.py`), one_time_code, big, emoji_style,
  find.excerpt, msginfo.moment, details.length_name and bubble.py/cards.py/poll.py's small
  helpers (length, size_text, counted, asks, site, kind_of with Gio's descriptions).
- `make_inbox_status.py`: StatusBook and the strip's words, TZ Asia/Kolkata.
- `make_inbox_thread.py`: a real Thread driven by a stand-in service that answers at once
  (ListMessages: ts <= before, the newest `limit`, oldest first), TZ Europe/Berlin, "now"
  2026-11-15 12:30. The stand-in answers ListMessages inside the call, so what a page asks
  for comes before what was asked after it. After the 200 scenarios, 1,500 `bubble` cases: real
  bubble.py Bubbles (Photo, Moving and Map stood in for: no files, no network) of made-up messages
  of every kind, with what their labels and classes say (the words' markup, stamp and ticks, big,
  the code's button, who and hue, reaction pills, a voice note's length, a video's badge, a poll's
  asks and total, a card's title, description and site).

Probes (read-only):

- `sidebyside/compare_inbox.py [SECONDS] [EVERY]`: `inbox.services` and `inbox.bar` of a
  test-profile core (`--modules inbox --observe`) against client.Services + Feed.view() on
  this session bus. Prints no account data.
- `sidebyside/compare_inbox_read.py [ROUNDS] | --self-test | --real [SAMPLES]`: chat lists,
  conversations and recent chats of a core and of the real Python classes on one private Demo
  daemon, driven through a message, typing, an edit, a deletion and a call. `--real` reads your
  accounts on the session bus (core in observe mode, the Python limited to READ less Media),
  prints only areas, indexes and field names, compares the peek's first four chats, and counts
  a difference only when two samples running show it.
