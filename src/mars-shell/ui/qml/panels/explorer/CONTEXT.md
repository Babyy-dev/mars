# panels/explorer: the file explorer's windows

Contract: `core/INTERFACE.md` 3.1q `explorer`; core half: `core/daemon/src/modules/explorer/`.

- `ExplorerApp` is the root of `mars-ui --app files` (app id `dev.marsian.files`), its own
  process, not the shell's. An `Instantiator` makes one `AppWindow` per window from a
  `ListModel` of keys; what each window was asked for (folder, chosen paths) sits in
  `asked[key]` and is read once at creation. A closed window's row is removed on the next tick
  (never from inside its own `closed` handler); the last one says `explorer.leaving` and quits.
- On every connect it says `explorer.ready`: the ui client subscribes its topics before it
  announces the connection, so core's events can't arrive before `explorer.events` is followed.
- `items` open one window per parent folder with those files chosen; `properties` open one
  Properties window for all of them. A `trash:` folder opens on the Trash view.
- Each window hosts the shared `panels/files/FileBrowser` in its open mode and reports the
  folder it shows with `explorer.went` (core remembers the last one). Activated files go to
  `spawn.open`. Nothing from `panels/files/picker/` or the browser's pick-side props is used.
- The window is deliberately thin until the explorer's design lands: no toolbar, status line,
  trash toast or delete confirmation yet.

## Clipboard

- Cut, Copy and Paste go through the system clipboard, so files move between the explorer
  and other apps both ways. `fileops.clip` gives the bytes, `Shell.offerFiles` sets them as one
  selection (plus the picture itself when one image is copied, so chat apps paste the image).
  Paste reads the file types the clipboard offers (`Shell.clipboardFiles`), asks
  `fileops.clipped` for paths, and starts `fileops.copy` or `fileops.move` into the folder.
- After a cut is pasted, `ClipboardCuts` (one per process, on `ExplorerApp`) follows
  `fileops.jobs` only while such a move runs. When it ends `done` with no problems, the
  clipboard is cleared if it still holds the same offer, whichever app made it; any other end
  leaves it, so the cut can be pasted again.
- The compositor takes a selection only from the focused window, with its last input serial:
  the offer is set when core answers a key press or menu choice, while the window still has
  focus.

## Name clashes

- `ClashQuestion` follows `fileops.jobs` and asks about the oldest job of this window (`window`
  is the window's token) that is `asking` with a `clashes` ask: one `WindowDialog` per job,
  as the shell's other in-window questions look. Skip / Keep both / Replace answer `all`;
  Escape or a press outside send `fileops.cancel` (nothing is written before the answer); in
  the Compare list the same Escape, press outside and Cancel go back to the question. It closes itself when the job leaves `asking`, and the next asking job opens it again.
- Keep both is the first focus, not Replace: Enter on a question that appeared under the
  pointer must not send files to the Trash.
- It follows `fileops.clashes/JOB` while it shows (the heading needs to know whether every row
  is a name the drive can't hold; then Replace goes and Keep both reads "Change names").
- Compare widens the same dialog into `ClashCompare`: each row ticks Existing and/or Incoming.
  Existing only is `skip`, Incoming only `replace`, both `keep_both`; unticking the only ticked
  side moves the tick across, and a row that isn't `replaceable` can't drop Existing. The first
  ticks: Incoming when the incoming file is newer, else Existing. Continue sends `each`.
  A tile that takes keyboard focus scrolls its row into view.
- Clash `modified` is in seconds (file rows are in ms). Pictures: the browser's own row when the
  path is listed in the window (its `thumb`), else the file decoded by `FilePicture` for the
  formats file rows mark `image`, else the kind's glyph.

## Properties

- `PropertiesWindow` is its own `AppWindow`, one per request (Alt+Enter, the menu's last item,
  `explorer.show {properties}`), kept by `ExplorerApp` beside the browser windows; the process
  leaves when both lists are empty. Its min and max size are equal and set before mapping
  (Hyprland reads size hints only then): the size is fixed (`propertiesHeight`, or `propertiesSeveralHeight` for several
  items) and the page scrolls when text zoom needs more.
- `props.details` is asked again after every change: the window shows the file as it is, not
  the choice made. `files.details` gives the kind text and picture size; `props.size` streams
  the size while the window shows (the walk stops when it closes). Its `folders` counts what is
  inside the named folders, not the folders themselves.
- Access is edited for one item only (several items show facts only), and only for the
  user's own files; links show no access rows (`props.permissions` skips them). Read means
  `r--` for a file and `r-x` for a folder. "Allow running as a program" sets execute for the
  owner and for whoever can read, and clears it for all.
- "Apply to everything inside" is a `fileops.permissions` job tagged with the opening
  browser window's token, so it shows with that window's jobs and has the job's undo. Files
  get the folder's read/write choices without execute; folders get execute wherever read is.

## Trash view

- Restore, Delete forever and Empty Trash act on the view's rows (`trash`, `trash_name`,
  `device`, `inode` from 3.1n). Restore clashes come back as the job's `clashes` ask, so the
  window's `ClashQuestion` answers them as for a copy.
- Delete forever (menu, Shift+Delete) and Empty Trash (footer, background menu) ask first in
  the window's `ConfirmDialog`: neither has an undo.

## Archives

- A chosen archive (`browsable` rows) gets Extract here (disabled where the folder can't
  change) and Extract to…, one `fileops.extract` per archive; progress, clashes and undo are
  the job's, as for a copy. Extract to… asks the shell's picker (`files.pick` mode `folder`,
  starting beside the archive) and extracts on its answer; a cancel says nothing.
- Inside an archive the menu is Open, Open with, Copy and Extract to… (the background: Extract
  all to…, Show hidden files). Open and Open with run `files.unpack` first and hand the
  unpacked paths to `handlers.open`. Cut, Trash, Properties and Paste are not offered and their
  keys do nothing there.

## Archive passwords

- `PasswordQuestion` is the window's sheet for `files.archive_password` prompts: one with a
  `window` (an extract job's) shows in that window; one without (browsing, `files.unpack`) in
  every window whose folder is inside that archive. It follows `prompts` only while the window
  is inside an archive or has an extract job running.
- Unlock sends `prompt.answer` and clears the field at once; the text is never kept or logged.
  A rising `failed` shakes the card (`WindowDialog.shake`) and core's `error` shows in red.
  Cancel, Escape and a press outside send `prompt.cancel`; the sheet closes when the row goes.

## Progress

- `JobDetails` answers the browser's `progressAsked`: the window's `Menu` with `overChoices`
  holding `panels/fileops/JobList`, under the progress line or ring that was tapped. A row asks
  for its job; a ring for every job whose `into` is one of that place's destinations. The list
  is live (`fileops.jobs`, followed while `destinations` is not empty) and keeps only jobs not ended.
- The window follows `fileops.summary` for the rings; nothing else is followed for progress.

## Undo

- Ctrl+Z calls `fileops.undo {window}`: core picks the newest undoable action of this window
  (jobs, and "New folder", which the explorer's `FileBrowser` sends as `fileops.new_folder` via
  `newFolderVerb` + `windowTag`). Nothing is kept in the ui.
- `ExplorerUndo` follows `fileops.jobs` only while the started undo job runs. When it ends
  with `no_trash` problems and a token on its row, the window's `ConfirmDialog` asks "Delete N
  items forever?" and only on Delete Forever calls `fileops.undo {undo: token}`.
