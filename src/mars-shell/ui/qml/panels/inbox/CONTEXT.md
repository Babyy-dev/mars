# panels/inbox: the peek, the Inbox window, the call card (not chat/)

The Python under `src/mars-legacy/mars_shell/panels/inbox/` (minus `chat/`) is the spec: panel.py
(`InboxPeek`, panel `inbox`), window.py (`InboxWindow`, panel `messages`), call.py (`CallCard`,
layer `inbox-call`), chats.py, switcher.py, accounts_page.py, footer.py, apps/.

## The open conversation is chat/'s

- Both the peek and the window embed `ChatView` (its contract is in chat/CONTEXT.md): the peek's
  is `narrow` and hands a clicked photo to the window (`open messages SERVICE CHAT MESSAGE`,
  then `view`); the window's covers the whole window with its viewer (`viewerHost`). Escape asks
  `stepBack()` before the conversation is closed; the head calls `openFind()` (also Ctrl+F) and
  `toggleDetails()`; the Starred page is chat/'s `StarredPage`, its pick opens the chat and
  `seek`s. Drafts (`drafts`) give the rows their "Draft:" line.
- Still to settle with chat/: a forum's topic bar and a read-only chat's footer
  (apps/telegram/topics.py, footer.py) live in the conversation's bar and composer slots; they
  need a `topic` property and a footer slot on ChatView, and the topics from core.

## Missing from core (the UI binds to these shapes; without them the parts stay empty)

- `inbox.accounts` (state): the Accounts page as accounts_page.py decides it, `{installed,
  accounts: [{name, title, glyph, tint, sub, sub_error, dot: "on"|"attention"|"alert"|"" (spinner),
  word, trail: "Remove…"|"Cancel"|"", ask: "scan"|"password"|"sign_in"|"signed_out"|"", qr: [rows],
  steps: [..], hint, state}], addable: [{unit, name, glyph, tint, sub, error, adding}]}`. `name`
  is the service (what commands take), `title` what the row says. Every app is always addable:
  one more account of it goes to the next free unit (`whatsapp2`). The add
  timeout, removing (logout, then the unit), failure words and the QR matrix are core's. The
  commands `inbox.account_add`, `account_remove` and `account_password` are built;
  `account_sign_in {service, address, password}` answers Gmail's `sign_in` ask (`hint`: the
  address last used, prefilled). A refused answer's words are the error's `msg`.
- `inbox.overview.accounts_first`: the window opens on Accounts while one waits to be linked
  (window.py `on_show`). Without it the window opens on the chats whenever one is connected.
- `inbox.chat/SVC/CHAT`: `subtitle`, the head's line when nobody types: the chat's about and
  kind, a group's members "Asha, Ravi, Meera and 5 others" (window.py `pick`, Members).
- "Seen by N" on a status post (MessageInfo).
- `clipboard.copy {text}` for the UI's copy (Copy, a one-time code, an invite link) and
  `inbox.copy_media {message}`.

## Choices kept from the Python

- The peek lists `inbox.chats/peek` (newest first, pinned or not); the window
  `inbox.chats/VIEW/LIMIT[/archived|/search/Q|/folder/N]`, growing LIMIT by a page (80) when the
  list is scrolled within 200 px of its end and core's rows end in `more`. A new name is a new
  topic, empty until core answers, so the window shows the last one that was ready (a second
  `Topic` takes the asked name once it is): growing or searching never empties the list under the
  fingers. The window's ChatRows gets that topic's rows, so a changed chat updates its row in
  place; an array made at each change rebuilt every row, a 100-200 ms stall per incoming message
  while scrolling. The peek and the call's people pass plain arrays.
- Search waits 160 ms after the last key before the topic changes.
- A chat asked for by id (`open inbox SERVICE CHAT`, a clicked notification) is shown once core
  has its first page (`inbox.chat/...` `loading` false); until then the peek shows its list, and
  it first appears only once the chat is here or `appearWaitMs` has passed, as it waits for the
  list. panel.py waited for GetChat the same way (`go_wanted`). Jumped to before that, the page
  had no name (a notification carries none), so no head, and no messages: only the composer.
- The chat menu's choices follow chats.py `choices()`: none for a chat with no message yet.
- The call card hangs under the inbox icon on its own keyboard-less layer; the add-someone
  search takes the keyboard on demand only while that tray is out.

## Slack's accounts

- A workspace account is named by its `title` and shown by its `picture` (the workspace's icon)
  wherever core gives one: Accounts rows, the switcher's lines and All's filter (a Menu choice's
  fourth part), the thread head's chip, and a chat row's app mark (`badge_picture`, so two
  workspaces' rows differ in All). The app's glyph stays while the picture loads or is missing.
- A reply's notification opens `[service, chat, "replies", parent]` right after `[service, chat]`:
  the window or the peek opens the chat, then its replies pane on that parent.
- An account in State "sign-in" asks `workspace` (the workspaces Zen is signed in to; one another
  account already has is disabled, "Already added"; a pick sends `inbox.account_workspace`) or
  `zen` (none signed in). "Try Again" is `inbox.reload {topic: "inbox.accounts"}`: core asks the
  daemon's Workspaces again; "Open Slack in Zen" opens app.slack.com through `spawn.open`.

## Your own availability (Slack)

- The you row (`MeRow`, a chats row of type "me", account views only) follows `inbox.me/SVC`
  while it shows; its popover (`MeMenu`) is the shared Menu: the status editor over the
  choices, Active / Away and the pause under them. A choice or Save sets and closes; Active /
  Away and the pause act and stay open, so the change shows (the row's mark pops; the pills
  give way to "Paused until …" and Resume).
- "Set for all workspaces" is the menu's checkable row, above the choices (a choice closes the
  menu at once, so the scope comes first). It starts off at every opening.
- The row's own `service` addresses everything (never the view shown now): a list being
  replaced can't follow or act on the next view's account. The row follows `inbox.me` only while
  it is on screen in a shown window; the window closes its menus when it hides.
- The clear-after pills are core's (`inbox.me`'s `clear_after`); a pill or choice is sent back
  with its `seconds` and `ends` (core works out "today" and "week" as the command arrives). A
  status already set keeps its own end as the first pill ("until Friday").
- "Until tomorrow" pauses to 09:00 (`Tokens.pauseMorningHour`): before 05:00
  (`pauseNightEndHour`, still the night before) today's, from then on tomorrow's. `inbox.pause`
  takes minutes, rounded up and at least 1 (0 resumes), counted in real time, so a DST night is
  an hour shorter or longer. A kept status end already past is sent as 1 s: it clears now.
- In All and For you, a DM row's mark moves to the face's top corner: the app badge holds the
  bottom one.

## Changed from the Python

- The window opens on All, not For you (the user's choice, 2026-11-18). All's filter (the button
  beside the title) hides accounts from All only: core keeps the set (`inbox.show_in_all`) and
  marks each switcher line `in_all`.
- Ctrl+= / Ctrl+- / Ctrl+0 zoom the window's text (`TextZoom`, 0.8 to 1.6), until it closes.

## Gmail in the window

- Labels are folders (`inbox.folders/SVC` rows with `label: true`): the pills, the chips in a mail
  thread's head (`inbox.chat/...`'s `labels`) and "Labels…" in the chat menu and a mail card's
  menu (`LabelChoices`). The checklist is made when the submenu opens, so a chat menu in All,
  whose service's folders were never asked, still fills once core answers. No new labels here.
- Search in a view with `finds`: typing searches what is here (`/search/Q`); Enter asks the
  account's own (`/find/Q`), the list hidden under a spinner until the answer; typing again goes
  back to `/search`. A query with "/" (Gmail's dates) needs core to take the rest of the topic's
  name as Q.
- A new mail is a page of the pane (`NewMailPage`, chat/), opened by the head's button or Ctrl+N
  in a view with `compose`, or by picking a chat of kind "mail-draft". Its `MailDraft` lives in
  the window, not the page: a page closed while its first save is out still has its last words
  saved, under the thread that save answers.

## The call card

- One stage for every call (CallStage): a voice call (and any call while it rings) shows their
  face over their blurred photo, the line and the controls under it; a video call shows their
  picture (a group's in tiles), yourself in the corner, the name and line over the top and the
  controls over the foot. With no picture of theirs, the face shows on the video stage too.
- The line (CallLine) is made here, as call.py `say()` made it: the state, then on a call the kind,
  how many are in a group's, the time from `since` (ticking each second only while on), muted,
  the camera note. Core sends no `line`.
- The card's layer covers the screen (input only on the card) so the card can be moved anywhere
  (`Movable`); its place and a video call's size last until the call ends.
- A video call can be made small (`collapsed`: their picture, mic, camera and hang up) and back,
  and resized by its corners (`chosenWidth`), within `callRoomShare` of the screen and never
  narrower than its controls. The size button and the click on their picture of call.py are
  gone: these replace them.
- Status posts last 5 s, a line 45 ms longer per character past 80; a press held over 220 ms
  pauses instead of stepping. Leaving the last post goes on to the next person with something
  unseen and the same muting.

## Not built

- The call's reactions tray has no "+" (any emoji): the emoji panel can't answer back to a
  caller yet (reactions.py `pick_emoji`).
- Status: the composer's photo or video comes from `inbox.pick_file`; videos and voice notes
  aren't played (status.py's players), their posts show for their length.
- Initials of names in scripts without case (CJK) show "#": QML's regex has no `\p{L}`.
