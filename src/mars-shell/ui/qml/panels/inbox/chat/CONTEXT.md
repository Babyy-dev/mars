# inbox/chat: one open conversation

The Python under `src/mars-legacy/mars_shell/panels/inbox/chat/` is the spec. The QML module is
flat (one `Mars` namespace), so files here are named `Thread*`, `Message*`, `Compose*` and the
like, apart from the window's `Chat*` and `Inbox*`.

## Contract with the inbox window and the peek

`ChatView { service; chatId }` shows `inbox.thread/SERVICE/CHAT` and `inbox.chat/SERVICE/CHAT`.
An empty `chatId` shows nothing and follows no topic.

- `narrow: bool` (false): the peek's thread (thread.py with chars 34): 240 px pictures, no attach
  button, and a photo or video clicked emits `photoPicked(messageId)` instead of opening the
  viewer (the peek hands it to the window).
- `viewerHost: Item` (null): what the photo viewer covers, the window's content (window.py lays
  it over the whole window). Null: the ChatView itself. The viewer is laid over it as its sibling
  (so it can be drawn blurred behind the viewer: `MediaStage.behind`, viewer.py's Backdrop) and
  hidden under it once the viewer is in, as viewer.py did (the window is see-through).
- `appBar`, `appFooter: Component` (null): what an app puts over the messages (a forum's topics)
  and in the composer's place (a channel you can't write in: its Mute), thread.py set_bar and
  set_footer. A forum topic's messages alone are core's to give (a topic of the thread topic).
- `about: string` (read only): the line under the chat's name in the head ("typing…", "online",
  "last seen 21:40"); thread.py's on_about.
- `drafts: var` (read only): `{"SERVICE/CHAT": text}`, what was left written in each chat, for the
  list's "Draft:" lines (thread.py's drafts dict shared with chats.py).
- `closed()`: Escape reached the conversation with nothing left to step back from.
- `chatPicked(service, chatId)`: a name in a message, a contact card's Message, or a member in
  the details was clicked: the host opens that chat (thread.py on_open).
- `photoPicked(messageId)`: narrow only, see above.
- Functions: `focusField()`, `openFind()` (Ctrl+F), `stepBack(): bool` (Escape: the details, a
  search, a reply, an edit, a recording, a held file, the poll or place form; false if none),
  `seek(messageId, ts)` (go to a message, older pages loaded on the way: starred, pinned),
  `toggleDetails()` (the head's name or picture), `view(messageId)` (the viewer at a message once
  the conversation has it: the window opened from the peek).
- `StarredPage {}` (every service's starred messages; `load()` asks again) emits
  `picked(service, chatId, messageId, ts)`; the host opens the chat, then calls `seek`.

## What the view keeps itself

- A mouse drag selects a message's words (`ReadText`) and never scrolls the thread; the wheel,
  touchpad and touchscreen do. thread.py's labels weren't selectable.
- Scrolling: stuck to the end while at it (within `messageNearBottom`). Only a scroll on purpose
  (the touchpad, the wheel, a drag, the glide down) decides that: the ListView moves `contentY`
  itself whenever rows above change height, and those moves must not unstick it. Sending sticks
  it again, as thread.py's send did. Older pages asked with `inbox.more` within a screen of the
  top or once a coast is headed there (Elastic's `reach`; thread.py asked within 120 px, so a fling
  hit the top before the page came), the landing on the unread line, the way back down and its
  count of new messages arrived while scrolled up, going to a message (`ThreadSeeker`: older
  pages until it is there, at most `messageSeekPages`). The end it sticks to waits while the list
  moves on purpose and follows once it stops.
- A ListView keeps what is in view still only for rows that go in above the first row in view;
  rows that go in at that row's index are laid out in view and push it down (QQuickListView's
  applyInsertionChange). An older page arrives so whenever the list reached its top first, so the
  list holds the first message in view (by id: day lines are renumbered with each page) and puts
  it back where it was, as thread.py's keep_from_end did, in the window's `afterAnimating`: after
  the frame's layout has the rows and before it is drawn. A `callLater` could come after a frame
  drawn with the rows pushed down. The move goes through `Elastic.moveKeepingSpeed`, so a coast
  goes on through it.
- A mail chat keeps every row made (`mailKeepRows` of cache). A ListView guesses the height of
  rows it hasn't made from the average of those it has; one open mail is screens tall and the
  day rows draw nothing, so with the rows above out of the cache the guess made the list about
  three times too tall and the scroll thumb jumped and changed length as they came back.
- `inbox.attend {attended, bottom}` is sent whenever the window's activity or "at the end"
  changes: core marks read and keeps the daemon's Viewing heartbeat from those two inputs.
- A poll's choice shows at once (thread.py PollView.choose) and is sent; core's next row puts the
  counts back if it failed.
- Drafts live here (`Composer.drafts`), as thread.py's dict did, for as long as the view lives.
- Up and Down on the first or last line walk back through what was sent: this session's sends first (any chat), then your own messages in this thread. Kept only for the view's life.
- Voice notes and the viewer's videos play here (QtMultimedia), as INTERFACE 3.24 says. A GIF
  (`kind` video with `gif`: an MP4) plays through `VideoFeed` instead, silent and looping, in its
  bubble while the conversation moves (`moving`: attended, no viewer over it) and at least half
  of it is in sight (thread.py's motion()), held on its first frame otherwise; and in the viewer
  while shown. The neighbours either side in the viewer start no decoder. A real `.gif` file
  plays through `AnimatedImage` the same way. Not kept: thread.py's limit of three at once.
- The viewer's neighbours are `ViewerPicture`s with the same source size as the shown one, so the
  image cache hands the shown one its picture at once when a swipe switches mid-move.
- The viewer's strip is viewer.py's Strip: the shown picture always in its middle, the strip one
  motion with the pages (it sits at `at + towardNext` while they move, so under the fingers it
  moves exactly with them), and the wheel or two fingers on it look along it until the next step.

## Mail threads

A chat whose `kind` is "mail" (`chatState.chat.kind`, a Gmail thread; `ChatView.mail`) is the
same view with its parts swapped, so the peek and the window get it alike:

- Rows are `MailCard`s (full width, no day lines) built from each row's `mail` object: `from`,
  `address`, `to`, `cc` (one line each, "" when none), `when`, `rich` (RichText), `attachments
  [{index, name, size, glyph}]`, `starred`, `original`. The folded line's first words are the
  row's plain `text`.
- Folding (`MailFolds`): the last row and every row after `#unread` start open, the rest folded.
  A card shown open stays open when a newer mail arrives, so nothing folds under the reader; a
  click on a card's head folds or opens it. Forgotten when the conversation changes.
- The composer becomes the reply box: Reply / Reply all, any number of files (`files`, each
  from `choose_file` or a drop), Ctrl+Enter sends (Enter is a new line), no voice, mentions,
  typing or link previews. `inbox.reply {message, text, everyone, files}`, `message` the mail a
  card's menu chose to answer, else "" (the daemon picks the newest mail not from you). A
  failure puts the words and files back, as a failed send does.
- A card's menu: Reply, Reply all, Star, Open original (`inbox.original`), Copy, Move to Trash
  (`inbox.delete`, two steps). An attachment chip calls `inbox.attachment {message, index}`,
  a spinner in its place while it is fetched.

## Missing from core

Every acting command answers `denied` in a dev core; the view shows the refusal where the Python
said its failures (the field's placeholder, `ChatView.complain`).

- `inbox.copy_media {message}` and `clipboard.copy {text}` (Copy, a one-time code, an invite link).
- A failed send stays in the thread as a row with `ticks: failed`; the error's `detail.message`
  names it. The composer sends `inbox.drop_unsent {message}` for it when it puts the words back
  into an empty field, and leaves the row when the field has new text.
- `inbox.typing {what}` is sent on every key; core tells the daemon at most every 8 s and takes
  it back 5 s after the last one. The view sends "" when the field empties.
- Reads: `inbox.search`, `message_info`, `starred`, `chat_info`, `place_search`, with the shapes
  in INTERFACE 3.24 "As built (conversation)". Members (for "@") and a link's preview are read
  through `inbox.call_method` (Members, LinkPreview).
