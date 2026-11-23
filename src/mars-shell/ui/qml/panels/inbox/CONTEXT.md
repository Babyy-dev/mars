# panels/inbox: the peek, the Inbox window, the call card (not chat/)

The Python under `src/mars-legacy/mars_shell/panels/inbox/` (minus `chat/`) is the spec: panel.py
(`InboxPeek`, panel `inbox`), window.py (`InboxWindow`, panel `messages`), call.py (`CallCard`,
layer `inbox-call`), chats.py, switcher.py, accounts_page.py, footer.py, apps/.

The window and the peek sit at the top; `list/` is the chat list and its menus, `accounts/` the
sign-in asks and the accounts page, `call/` the call card, `status/` stories.

## The open conversation is chat/'s

- Both the peek and the window embed `ChatView` (its contract is in chat/CONTEXT.md): the peek's
  is `narrow` and hands a clicked photo to the window (`open messages SERVICE CHAT MESSAGE`,
  then `view`); the window's covers the whole window with its viewer (`viewerHost`). Escape asks
  `stepBack()` before the conversation is closed; the head calls `openFind()` (also Ctrl+F) and
  `toggleDetails()`; the Starred page is chat/'s `StarredPage`, its pick opens the chat and
  `seek`s. Drafts (`drafts`) give the rows their "Draft:" line.
- A chat whose state says `readonly` (`inbox.chat/SVC/CHAT`, a Telegram channel you can't post
  in) has no composer: ChatView shows "Only admins can post here" in its place (footer.py).
- A chat whose state says `missing` (an id the daemon doesn't know, as a stale notification
  carries) is never opened by the peek: it stays on its list.
- Still to settle with chat/: a forum's topic bar (apps/telegram/topics.py) lives in the
  conversation's bar slot; it needs a `topic` property on ChatView and the topics from core.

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
- `clipboard.copy {text}` for the UI's copy (Copy, a one-time code, an invite link). Media is
  copied by the UI itself (`Shell.copyFile`, below).

## Choices kept from the Python

- The peek lists `inbox.chats/peek/LIMIT` (newest first, pinned or not); the window
  `inbox.chats/VIEW/LIMIT[/archived|/search/Q|/folder/N]`. Both grow LIMIT by a page (the window
  80, the peek 20) when the list is scrolled within 200 px of its end and core's rows end in
  `more`. The peek shows 7 rows' height and scrolls the rest (the user's ask of 2026-11-19; the
  Python's peek was 7 rows and no more); its page is small because rows aren't recycled, every
  one loaded is built with its picture as the peek opens, and it starts again from one page at
  each opening. A new name is a new
  topic, empty until core answers, so the window shows the last one that was ready (a second
  `Topic` takes the asked name once it is): growing or searching never empties the list under the
  fingers. The window's ChatRows gets that topic's rows, so a changed chat updates its row in
  place; an array made at each change rebuilt every row, a 100-200 ms stall per incoming message
  while scrolling. The peek does the same; the call's people pass plain arrays.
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
  while it shows. Core sends it first in the chats list (core decides when it exists); the
  window lifts it out (`InboxWindow.you`) and the side pins it in its foot, under the hairline
  that ends the list and over Accounts / Archived / Starred, so it never scrolls away. Its
  popover opens upward (`Menu.over`): the status editor over the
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

## Milestone 3: views, order, threads in All (2026-11-19)

- All stays conversations: an app's own tools (the + menu, Browse channels, New channel, the you
  row, Threads/Activity/Scheduled) show only in its own view. The title row's right button is
  All's filter in All, the + in a view whose line has `creates` (one entry acts at once: Gmail's
  New mail, Ctrl+N stays), nothing in For you. Browse and New channel are pages of the pane
  (`page` "browse", "new_channel", for `pageService`); Escape goes back as from Starred.
- Ctrl+` and Ctrl+1..9 pick the view whose line's `key` matches (core numbers them in the
  user's order); Ctrl+0 stays the zoom reset. The switcher's lines and the Accounts rows show
  the key as caps.
- One order (core's `inbox.order`): the switcher's account lines are `movable` Menu choices and
  the Accounts rows wear a `ReorderHandle`. Both keep what is shown until core's answer has the
  order asked for, then hand the rows' leftover glide over (`commit`), as PillRow does; the
  Accounts page's Repeater shows `laid`, not the topic's array, for that reason.
- A row with `thread_line` (a reply in a followed thread, lifted into All, For you or the peek)
  says "↳ in thread" then the line; picking any row with `opens` opens `opens.chat`, then its
  replies on `opens.parent` (or `seek`s `opens.message`), in the window and the peek alike.
- The status strip has your own face per status service (an add face while nothing is posted
  there), each with its app's mark once there are several. The composer hides the text card and
  colours for a service without text posts (the own row's `text_posts`, else the view line's
  `status_text`) and asks for a photo or a video instead.
- A chat whose state says `huddle` shows "Huddle on" with Join (`inbox.huddle`) under its name,
  and its row a green headphones mark.

## Changed from the Python

- The window opens on All, not For you (the user's choice, 2026-11-18). All's filter (the button
  beside the title) hides accounts from All only: core keeps the set (`inbox.show_in_all`) and
  marks each switcher line `in_all`.
- Ctrl+= / Ctrl+- / Ctrl+0 zoom the window's text (`TextZoomKeys`, design: 0.8 to 1.6), until it closes; off while the status composer or viewer is open.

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
  controls over the foot. With no picture of theirs, the face shows on the video stage too,
  centred over the controls, or higher when its words would run under your own picture.
- A group's face is everyone in it (CallCrowd): one face each with their name, as many as fit
  beside the size button, then "+N". The daemon sends each person's picture and, for a call
  that began between two, a name made of everyone's; the one big face is only for a call with
  nobody listed yet (a group's call still ringing).
- The line (CallLine) is made here, as call.py `say()` made it: the state, then on a call the kind,
  how many are in a group's, the time from `since` (ticking each second only while on), muted,
  the camera note. Core sends no `line`. The camera note's wording (status line, self-view
  words, tooltip) is `CallCard.cameraNote`, read by CallLine, CallStage and CallActions.
- The card's layer covers the screen (input only on the card) so the card can be moved anywhere
  (`Movable`); its place and a video call's size last until the call ends.
- A call can be made small (`collapsed`) and back, except while it rings. A video call keeps
  their picture, mic, camera and hang up; a voice call becomes a bar (`bar`: a small face, the
  name over the time, mic and hang up). A video call is resized by its corners (`chosenWidth`),
  within `callRoomShare` of the screen and never narrower than its controls. The size button
  and the click on their picture of call.py are gone: these replace them.
- Going small and back is one motion on FIT: the card's size, `toBar` (a voice call's face, name
  and controls moving between the middle and the bar) and `toSmall` (the controls' height) start
  together. The face is one avatar (`Morph`), the name one label; the two lines and the camera
  button fade while the rest slide (the controls are a `SlideRow`).
- Status posts last 5 s, a line 45 ms longer per character past 80; a press held over 220 ms
  pauses instead of stepping. A video or voice post is fetched as it shows (`inbox.fetch` on
  `status@broadcast`; the viewer's copy of the post keeps no media, so the answer's path is
  played) and lasts as long as it plays; one that can't be fetched or played shows its preview
  for its length. Leaving the last post goes on to the next person with something
  unseen and the same muting.
- A post of someone else's counts as seen the moment it shows (`inbox.view_status`: the poster
  learns of it as their app would tell them). The viewer keeps the people as they were when it
  opened, so the order holds under it while the strip behind moves whoever was seen back; it
  remembers which posts it reported (`lookedAt`), since its own copy still says unseen.

## Not built

- The call's reactions tray has no "+" (any emoji): the emoji panel can't answer back to a
  caller yet (reactions.py `pick_emoji`).
- Status: the composer's photo or video comes from `inbox.pick_file`.
- Initials of names in scripts without case (CJK) show "#": QML's regex has no `\p{L}`.

## Shared pieces (round two)

- `InboxPage` is the skeleton for full-pane inbox pages (Starred, Browse, New channel, New mail): it owns the title, an optional `trailing` button, the `verb`/`args` loader (`rows`, `loading`, `failed`, `load()`), and the EmptyState looks for loading, failed and empty. Content goes in its default slot, laid out below the title; `stateY` places the state under any fixed header such as a search field.
- `chat/MessageMedia` decides which file shows a media message: `file` (poster for a video, else the media, else the poster), `still` (`file`, then `thumb`), plus `film`, `sticker`, `shown`. Bubbles, the viewer, the strip, link cards and status posts all read it.
- Avatar sizes are the ladder `Tokens.faceS/M/L/XL/XXL` (28/36/44/72/96); the named tokens alias it.
