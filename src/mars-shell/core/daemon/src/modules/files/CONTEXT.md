# files

Browsing folders and the file picker's sessions (INTERFACE 3.1l). Facts the code can't show.

## Zero idle cost

- No inotify fd, thread, cache or file handle exists while no `files.*` topic is followed and
  no pick is open. A watch is created with the first topic on a folder (or on `files.places`)
  and closed with the last; two families on one path share one watch.
- The MIME tables and `picker.json` are loaded with the first user and dropped 30 s after the
  last one ends. A new user within the 30 s keeps them.
- Recents are read once per follow and never watched; a search (walk or index) stops when its
  topic is dropped and never publishes after that.
- `ui.shown` is followed only while a pick waits; with no ui for 10 s (1 s in a test profile)
  the pick answers `unavailable`.
- Index searches share one session-bus connection, opened by the first and dropped with the
  MIME tables (each typed query is a new topic, so dropping it with the last search would
  reconnect per key).

## Why renames use RENAME_NOREPLACE

Check-then-rename races with another program creating the same name and overwrites its file.
`renameat2(RENAME_NOREPLACE)` makes the kernel refuse. A file system that doesn't support the
flag (some FUSE mounts) gets `failed`, not a racy fallback. The same flag undoes a trash.

## Trash (Freedesktop Trash spec 1.0, by hand; no GIO in core)

- Home trash `$XDG_DATA_HOME/Trash`, used when the file is on the same device (`st_dev`).
- Otherwise the file's mount top (`/proc/self/mountinfo`, longest prefix): `$top/.Trash/$uid`
  when `$top/.Trash` is a real directory with the sticky bit (not a symlink), else
  `$top/.Trash-$uid` (made 0700 if missing). gvfs mounts and read-only mounts: `no_trash`.
- Every trash folder used (`$uid`, `.Trash-$uid`, `files/`, `info/`) must be a real directory
  (lstat, never a symlink) owned by the user; a failing `.Trash/$uid` falls back to
  `.Trash-$uid`, a failing `.Trash-$uid` is `no_trash`. A path that holds its own Trash
  (`~/.local/share`, a mount top) is `no_trash` before anything is made.
- Name: the file's name, cut on a character boundary so `NAME.trashinfo` fits 255 bytes,
  then "name.2", "name.3"... until `info/NAME.trashinfo` is created with
  `O_EXCL`; `Path=` percent-encoded from the path's raw bytes (absolute for home trash, relative to `$top` for a drive),
  `DeletionDate=` local time `YYYY-MM-DDThh:mm:ss`. Then `rename` into `files/NAME`, never a
  copy. A failed rename removes the info file. `directorysizes` is not kept (the spec allows a
  stale one).
- Undo tokens live in the module (trash dir, NAME, original path, dev+inode of `files/NAME`)
  for 10 minutes. Trash names are reused once the Trash is emptied, so untrash refuses a
  `files/NAME` whose dev+inode differ, then renames back with NOREPLACE and removes the info
  file. Items that failed stay under a new token.
- `files.delete` uses `std::fs::remove_dir_all`, which does not follow symlinks. Paths are
  normalised first (`commands::entry_itself`): `link/` would make lstat follow the link and
  delete the target's contents.
- EINVAL from `renameat2` means "unsupported flag" only when the target isn't inside the source.

## Names

`naming::problem` is the one check for a new name (save, save_many, rename, check_name): not
empty, no `/` or NUL, not `.`/`..`, at most 255 bytes. `save_many` names come from apps (the
portal's `SaveFiles` `files`); a `..` or absolute name would otherwise escape the folder.
xdg-desktop-portal's source was not checked for its own filtering; core doesn't rely on it.

## Nothing blocks the module task

A dead gvfs/fuse mount can hang a stat for minutes. File-system calls run in blocking jobs:
`files.place` facts (exists, access, trash place) come with each folder read; a pick's start
folder and the answer's checks run under a 2 s limit (`timeout` on expiry); recents scans
(local and devices, and listing the devices) under 3 s, after which the list is `partial`.
Local recents read at most 5,000 entries per folder and keep only the newest 240 while
reading.

Folders on `fuse.*`, gvfs and network mounts (`fileops::mounts::stallable_top`, by the
path's text) are read by a helper process (`helped.rs`, `util/helper.rs`), one per mount
top, living 15 s after its last read: their stat facts come back in batches of 500, and 2 s
without a line kills the helper and answers the read with `error: failed`. MIME, kind and
thumbnails are still worked out in the core from those facts. Such folders get no inotify
watch (adding one walks the path, which can hang the task itself). Pick checks, recents and
listing the devices still use blocking jobs under their limits.

## Thumbnails

- `thumb` is read from the shared cache other programs fill (`~/.cache/thumbnails`), never
  made here. The file manager most installs carry writes only `x-large` (512 px) today, so
  `large` and `normal` alone found none on this laptop and every picture was decoded from the
  full file in the ui (48 screenshots: 1.5-2.8 s of CPU and ~25 MB more to open the folder).
- Sizes are tried `large`, `x-large`, `xx-large`, `normal`: the smallest one that is sharp in
  Quick Look and the preview pane first, a 1024 px one only before a blurry 128 px one.

## MIME types

- Suffixes are lowercased on their own (`name[at + 1..].to_lowercase()`), never sliced out of
  the lowercased name: `İ` and the Kelvin sign change byte length when lowercased.
- Lookup reads `mime/globs2`, `aliases` and `subclasses` from the user's data dir first, then
  each `XDG_DATA_DIRS` entry. The user's own types win: the user's `*.ts` is `video/mpeg`,
  which differs from what gio answers.
- gio (what Nautilus and the old pickers use) sniffs file contents when globs tie or none
  match. Core doesn't sniff for listings; the golden table (`daemon/tests/fixtures/files/
  gio_content_types.tsv`) records gio's answers and the test lists the names where gio's
  sniff differs and is accepted: `noext`, `.bashrc`, `libx.so.1`.
- Only `files.details` sniffs, and only for one file: a `textual` name whose first 32 KiB
  aren't text, or a name of no known type (`sniff.rs` reads each folder's `magic` file then
  and drops it; nothing is kept). Found in the wild: a 110 MB Matroska video named `.log`.
  `magic` only knows `application/x-matroska`, which `Kind` counts as video.
- Row `textual` is by name (`MimeDb::is_textual`: a `text/*` lineage, not image, video, audio,
  PDF or folder). `Kind` stays one word per row; CSV is `spreadsheet` and still `textual`.
- Unit tests that load MIME must use `/usr/share/mime` only (`system_types()`), not the
  user's data dir.

## Watching

- inotify events on a busy folder (a download, a build) arrive in bursts; a folder's changes
  are coalesced for 150 ms, then each touched name is re-stat'd once. An `ATTRIB` event is
  needed too: `dir_changes()` alone misses size and time changes of files written in place.
- A followed path that is missing (deleted, not made yet, `/run/media/$USER` before the first
  mount) waits on its nearest existing parent with `IN_MASK_ADD` (the parent may be watched as a
  folder too; a plain add would replace its mask). A create of a name on the path re-arms it
  and re-reads; `MOVE_SELF` drops the old watch, which still follows the moved folder.
- A second topic on an already-read folder must be published on open from the cached read,
  not waited for.
- 20,000 entries: first snapshot about 300 ms, one change about 320 ms including the 150 ms
  coalesce (one run, 2026-11-22).

## Search: index or walk

- The index is the tracker `org.freedesktop.LocalSearch3`, which is D-Bus activatable: core
  checks `NameHasOwner` and never starts it. It indexes only the home tree, not hidden
  folders, devices or network shares; for those the walk runs instead.
- fts matches file contents as well as names; only name matches are kept. LocalSearch already
  matches word prefixes ("downl" finds Downloads; `"downl"*` finds nothing); mid-word parts
  ("port" in report) only the walk finds.
- URIs (thumbnail keys, the `~under` prefix, portal results) are `file_uri::uri_of_path`,
  byte for byte GLib's `g_filename_to_uri` (`;` is `%3B`; raw non-UTF-8 bytes kept).
- The walk is bounded: breadth first, 20,000 entries or 2 s, no symlinked folders.

## Standard folders

`special.rs` reads `user-dirs.dirs` once per published batch of rows (folder, recents, search;
never trash rows) and marks folder rows whose path equals a configured dir. The Home listing
puts them first only for the default order (`name`, ascending): a stable sort after the normal
one, so they stay in name order among themselves.

## Test traps

- Only `files.view`/`order`/`hidden` are latest-wins (`latest_key`); acting and pick verbs
  sent without an id must never replace a queued one.
- The test Mirror caches: wait for `prompts` to empty before reading the next pick's row.
- Test outputs under `daemon/tests/common/files.rs`; the dev profile answers every acting verb
  `denied`.

## Archives

Paths may continue below an archive file; `archive/` (its own CONTEXT.md) splits them, keeps
one index per archive built from a helper child's notes, and fills folder listings from it.

## Devices: two lists for now

The Devices section here still reads `/run/media/$USER` and the gvfs folder itself. The
`drives` module (INTERFACE 3.1p) lists the same devices from UDisks2 with mount and eject; this
section moves onto `drives.list` after the picker's column work. `gvfs_device`, `gvfs_folder`
and `drives_folder` are `pub(crate)` for it.
