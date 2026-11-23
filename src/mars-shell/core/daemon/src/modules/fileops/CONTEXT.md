# fileops

Copy, move, duplicate, link, trash, delete, restore, purge and recursive mode changes for
the explorer (INTERFACE
3.1s). Its own module, so a long copy never queues behind a folder read in `files`. Facts the
code can't show.

## Zero idle cost

The owner task holds only the job list. No thread, timer or file handle exists while no job
runs: the 250 ms tick is armed only while a job is scanning, running or flushing (not while
asking or paused), and finished rows are dropped 10 minutes after they end (kept while they
hold problems or `left_in_both`, until `dismiss`).

## Threads, lanes, cancel

- Each running job has one `std::thread`; counters are atomics the tick reads. The thread
  checks `StopFlag` and `PauseGate` between 8 MiB (copy_file_range) or 1 MiB (read/write)
  steps and between entries, so cancel and pause act within one step.
- A lane is (source `st_dev`, target `st_dev`) of the first source; trash, delete and
  duplicate use (source, source). One job runs per lane, later ones show `waits_for`.
  `start_now` runs a queued job beside the lane's holder. A move whose sources all share the
  target's device is renames only and has no lane.
- Jobs of every kind (copy, move, duplicate, link, trash, delete, undo, restore, purge,
  empty, permissions) with a source or target on a `fuse.*`, gvfs or network mount
  (`mounts::stallable_top`, read from the mount table by the path's text, never by touching
  it; an undo also counts the paths in its plan) run in a helper process (`helped.rs`, `util/helper.rs`): one
  child per job, the whole `worker::run` inside it. Its notes come back as lines, progress
  as a mirror of the counters sent only when they changed (at most every 250 ms), so a
  stuck job goes silent and shows `stalled` by the usual 15 s rule. Pause, resume, answers
  and cancel go down as tells. Cancel kills the child at once when the job shows
  `stalled`, otherwise when it stays silent for 3 s after the cancel (a slow but live copy
  keeps sending progress). A killed or crashed child ends the job with a `failed` problem
  (canceled, or done with problems); its journal stays, so the next start offers
  `continue`/`discard`. Local disks keep the in-process thread.
- The job's trashed items, permission request and undo plan travel in the same `fileops.job`
  wire as the paths. Trash folders never sit on `fuse.*` or network mounts, so restore,
  purge and empty answer `gone` there at once instead of stalling; undo and permission
  jobs are the ones that can stall.
- The checks before a job exists are the only fileops work left in the core on any mount.
- The checks before a job exists (`not_found`, `into_itself`, `read_only`) run on a blocking
  thread under 2 s (`unavailable` after that).

## Safety rules the code follows

- Walking is by directory fds with `O_NOFOLLOW` and `AT_SYMLINK_NOFOLLOW`; full paths are
  never resolved again mid-walk. The scan's totals and mode changes use the shared
  `util::tree_walk` (the scan with `Mounts::Cross`, since a copy enters mounts inside a
  source; mode changes stay on the device); copying, moving and removing walk their own way,
  since each step there acts on two folders or must undo itself. A source root that is a symlink is copied as a link. Fifos
  are recreated with `mknodat`, never opened. Sockets and devices are `special` problems.
  Hard links inside a copied tree become separate files.
- `into_itself` compares dev+inode of `into` and every folder above it (by opening `..`),
  so a symlinked or bind-mounted `into` can't hide that it lies inside a source.
- A file lands under `.NAME.mars-part-JOB` (created `O_EXCL`, 0600), then data, then
  metadata, then `renameat2(RENAME_NOREPLACE)` to NAME: a final name is always complete. A
  new folder is built under its temp name and renamed once its contents are in; inside it,
  entries take their final names directly (nobody else can see them yet). Merging into an
  existing folder places every file by temp name and NOREPLACE.
- Replace = `renameat2(RENAME_EXCHANGE)` of the finished file with the old one; the old file
  (now under the temp name) goes to the Trash recorded under its original path
  (`files::trash::trashed_as`), or is removed where the device has no Trash. Never
  delete-then-create. FUSE without EXCHANGE: plain rename over, problem `replaced_for_good`.
- Cancel and every other halt (disk full, read-only) remove the temp names this job created
  and has not placed (tracked per job; never a walk of the shared target). Finished items
  stay.
- A name that appears after the scan is never overwritten: keep both, problem `kept_both`.

## The check-then-rename race on gvfs

gvfsd-fuse answers `RENAME_NOREPLACE` with EINVAL/ENOSYS. Only on `fuse.gvfsd-fuse`
mounts the placer falls back to `stat` the name, then a plain `rename` when it is free. A
program creating that name between the two calls loses its file. Accepted for gvfs only
(the alternative is not writing to network places at all); every other file system that
lacks NOREPLACE gets `failed`.

## Clashes and answers

- The scan lists every clash before anything is written. Folders always merge, so a folder
  meeting a folder is never a clash; the files inside it are. One ask per job: phase `asking`
  with `ask {kind: clashes, count}`, answered by `fileops.answer {job, all}` or per row with
  `each`; `on_clash` answers in advance. A file meeting a folder (or the reverse) can't be
  replaced: `replace` keeps both for those.
- The worker builds the rows (MIME table loaded only then) and hands them over with the ask;
  serving keeps them only while the job asks and publishes `fileops.clashes/JOB` only while
  it is followed. Per-row answers are looked up by the existing entry's path for `exists`
  rows and by the source path for `bad_name` rows (`clash_list::Answers`); anything not
  listed (a name taken after the scan) keeps both with a `kept_both` problem.

## FAT targets

- `Fat::of` reads `fstatfs` of `into` (vfat 0x4d44, exfat 0x2011bab0). exfat-fuse shows as
  plain FUSE and gets no name rules (the kernel driver is the one in use).
- Names with `" * : < > ? \ |`, control characters, or a trailing dot or space are `bad_name`
  clashes found by the scan over the whole source tree. The copy lands them under the
  proposed name with keep-both (a renamed folder never merges), or skips them.
- FAT32 files over 4 GiB - 1: `too_big` problem before the temp file is created; the rest of
  the item goes on, and a cross-device move keeps that item's source (`left_in_both`).
- A source that is the target itself (same dev+inode; copy into its own folder) is a
  duplicate, not a clash. A move onto itself does nothing.
- Duplicate names: "NAME 2.ext", 3, ...; `.tar.gz/.xz/.zst/.bz2` stay whole; a leading dot
  is not an extension.

## Moves

Same device: `renameat2(NOREPLACE)` per top item; a clash with a folder merges child by
child. `EXDEV` (another file system, a bind mount, a Btrfs subvolume) turns that item into
copy, then `Durable` makes it lasting: each written file is fsynced as it is closed, each
folder it made or renamed into is held (dup'd fd) and fsynced at the item's end; past 64
files or folders it switches to one `syncfs` of the target. Only then is the source removed;
a sync error keeps the source (`left_in_both`). A problem inside the item keeps
the source whole and names it in `left_in_both`. A skipped clash inside a cross-device item
also keeps the source whole (the rest of it is then in both places).

## Data and metadata

- `FICLONE` first (Btrfs/XFS reflink; fails fast elsewhere), then `copy_file_range` with
  explicit offsets, then pread/pwrite to EOF when copy_file_range says EXDEV/EINVAL/ENOSYS/
  EOPNOTSUPP or returns 0 early (procfs-like sizes lie). Every write loops until the whole
  buffer is out; bytes count once written.
- Holes via `SEEK_DATA`/`SEEK_HOLE` only on local file systems and only when
  `st_blocks * 512 < st_size`; the target is extended with `ftruncate`.
- Removable, FUSE and network targets get `fdatasync` every 256 MiB (so `rate` is the device's
  speed) and one `syncfs` at the end (phase `flushing`).
- Kept: permission bits without setuid/setgid, atime+mtime in ns, `user.*` and
  `system.posix_acl_*` xattrs. Not kept: owner, `security.*`, `trusted.*`. EOPNOTSUPP/EPERM is
  silent on non-local mounts and a `metadata` problem on local ones. Folders get mode and times
  after their contents (a 0555 folder would refuse its children).
- `MountKind` comes from the mountinfo parser in `files::trash` (one parser, longest prefix
  of the canonical path).

## Restore, purge, empty

- Items come as the trash rows' `trash`, `trash_name`, `device`, `inode`. Trash names are
  reused once a trash is emptied, so dev+inode is checked at admission and again right before
  each item is touched; a mismatch is `changed`, never acted on. `trash` must be a trash the
  `trash` module would list (`trash::lookup`), so purge can't be aimed at another folder.
- The info file is read again when the job runs; its path rules (drive paths stay under their
  top) are the `trash` module's, so a stick can't aim a restore outside itself.
- The trash name can differ from the original's (`a.txt.2`), so restore places the top item
  itself (NOREPLACE to the original name, EXCHANGE for replace, numbered keep-both) and hands
  the children of a merging folder to the move code. Across devices the item is copied into a
  temp folder beside the target first, then renamed to its name, synced, and only then
  removed from the Trash.
- A missing folder on the way back is made again with default permissions, silently.
- An info file goes only after its entry has left `files/`: a skipped or partly merged item
  keeps its row. Emptying also removes info files left without an entry and `directorysizes`.
- Replace during a restore puts the old file in the Trash it came from (the old file then sits
  under the restored item's trash name for a moment, before getting its own).
- Restore clashes go through the same clash list and answers as a copy; a top row is named
  by its trash name. Restore, purge and empty leave no undo token, and a restart shows no
  `interrupted` row for them (their temp pieces are still removed): a continue would need
  the trash rows, which the journal doesn't keep.

## Errors

Per-item failures (`denied`, `gone`, `special`, `too_big`, `failed`, `metadata`) go to
`problems` and the job goes on. ENOSPC/EDQUOT stops the job (`failed`, problem `no_space`),
EROFS too (`read_only`). `retry` reruns a failed or problem-holding job with every clash
answered `skip` and missing sources ignored, so only what is missing is redone.

## Mode changes (changing_modes.rs)

- Recursive `fileops.permissions` jobs: the rules (own files only, special bits kept, the
  `O_PATH` handle written through `/proc/self/fd/N`) are the `props` module's, called from
  here. No lane: chmod moves no data, so it never waits behind a copy.
- Children change before their folder (`TreeVisitor::left`). Each entry's handle is opened by
  name beside the walk's fd and must match the dev+inode the walk saw, else `changed`.
- Undo records path, dev+inode, mode and gid of each changed entry, sent reversed (a folder
  goes back before its contents, so a folder closed by the change opens first). Over 100 000
  changes the job keeps no undo (memory). Undo sets an entry back only when dev+inode still
  match (the move rule: ctime always moves with chmod).

## Undo

- Every entry a job puts in place under a name of its own is recorded with its dev+inode,
  size, mtime and ctime as it landed (stat after the final rename): a fresh top item once,
  and inside a merged folder each new entry (the merged folder was there before). Moves
  record each rename; trash records the `files::trash::Trashed` item. Nothing else.
- When a job ends its records become one token (`UndoBook`, memory only, 20 newest, 10 min).
  Using it starts an `undo` job with no lane. Move undo needs only dev+inode and birth time
  to match (a moved file may be edited); copy undo needs size and both times too, so an
  edited copy is never trashed. The birth time (statx) is there because ext4 and tmpfs give
  a just-freed inode number to the next new item, so dev+inode alone takes a swapped-in item
  for the original. Trash undo is `files::trash::restored`, which checks the trashed item's
  dev+inode itself.
- Move back is `renameat2(NOREPLACE)` to the recorded path; `EXDEV` moves it back through
  `tree_move` (only when it kept its name on arrival). Copies that can't go to the Trash
  stay (`no_trash`); they are never deleted.
- A Replace answer sends the old file to the Trash (`put_away_replaced` returns its
  `Trashed`); copy and move jobs record that as a `Trashed` item. An undo does every other
  item first and the `Trashed` ones last, so the new file is out of the way (back to its
  old name, or in the Trash) before the old one is restored; if the new file was left as
  `changed`, the restore meets the taken name (`exists`) and the old one stays in the Trash.
  Restore jobs that replace record nothing.
- `fileops.new_folder` and `new_file` are not jobs: the blocking answer returns a
  `commands::Made`, and `Serving` keeps its `Undoable::Made` as a standalone token (no job
  id). A folder is rmdir'd only if dev+inode match and it is empty (else `changed`); a file
  goes through the same Trash step as a copy (size, mtime, ctime must match).
- Tokens carry the job's `window`; `fileops.undo {window}` takes the newest live one
  (`UndoBook::latest_of`). Undo jobs keep no window, so Ctrl+Z never reaches a
  delete-for-good token.
- `no_trash` (copy or new file, drive without a Trash): the problem stays and the undo job
  records `Undoable::Forever {path, print}`. The ended undo job then has a token of its own
  (`undoes` is `Undo`); using it removes each item whose print is unchanged with
  `removing::remove_tree` (unlink per entry, never following links). The ui asks before
  calling it. Tests can't produce a drive without a Trash, so only the delete half is tested.
- Tests that put things in the Trash use the real drive trash under the scratch's mount and
  remove their own entries afterwards (`forget_trashed_from`).

## Journal (restart)

- A job writes `$XDG_STATE_HOME/mars/fileops/ID.json` (temp + rename) when it starts, when
  it first makes a temp name in a folder (before the name exists, so every folder holding
  its pieces is on record), and after finished top items at most every 2 s. It is removed
  when the job ends, however it ends.
- At start the module reads that folder once (no folder, no work). For each journal it
  removes the `.NAME.mars-part-ID` entries of that job id in the recorded folders and in
  `into` (only that id, only top level of those folders, never following links), deletes
  the journal, and shows an `interrupted` row naming the unfinished sources. Job ids then
  start above the highest journal id, so a new job never shares a temp-name suffix with a
  dead one.
- Recorded folders on a stallable mount are not touched by the core: `CutOff.parts_on_mounts`
  goes to a helper (`fileops.remove_parts`, 10 s without an answer kills it), and what it
  couldn't remove arrives later as problems on the `interrupted` row. A dead mount at start
  so delays nothing.
- `continue` re-admits the job under its id with `retrying` and the clash answer `skip`:
  final names are only ever complete, so a name already there counts as done.

## Arriving rows

- `ArrivalBoard` (`util/arrivals.rs`) is made in `modules::every_module` and handed to
  `files` and `fileops`, the one state the two tasks share. fileops replaces its contents
  on every publish (fraction rounded to 1%, so it changes at most a hundred times per
  item); `files` republishes its open folders when it changes. Empty while no job runs.
- The worker announces the current top item of a copy or cross-device move only when its
  name is free in `into` (the temp is shown as that name) or both are folders (merging).
  A name taken by a file, duplicates and links never arrive, so a row id is never shown
  twice.

## Summary

`fileops.summary` is computed on every publish from the job rows; it costs nothing while
no job exists. Each job's sidebar `place` is looked up once, in the admission check.

## Clipboard (clip.rs)

Core only turns paths into clipboard bytes and back. The ui owns the Wayland selection
through Qt, which offers every type of one `QMimeData` at once; `wl-copy` offers one type
per run, and a data-control client in core would hold a second seat object for nothing. So
holding a copy costs core nothing: the offer lives in the explorer process until another app
takes the selection.

Formats other programs read: GTK file managers and GTK/Qt apps take
`x-special/gnome-copied-files`; Qt file managers read `text/uri-list` and treat
`application/x-kde-cutselection` = `1` as a cut; terminals and editors get plain paths. A paste
prefers the copied-files list because it alone carries copy-or-cut in the same bytes as the
names. Plain text pastes as files only when every line is a path, so a copied sentence that
starts with `/` never turns into a copy job. Share URIs reuse the explorer module's gvfs
matching (2 s probe, only when such a URI is offered).

## Extract (extracting.rs)

Entries come out of an archive through libarchive in a helper child (files/archive/CONTEXT.md)
into `.NAME.mars-part-JOB` inside `into` (same device, journaled like any temp), then leave it
by the move code: renames with NOREPLACE, the clash scan of `clashes_on_return`, merge. So an
extract has the same clash sheet, keep-both and undo as a copy. The job thread waits on the
child through the core's runtime handle (`Work::runtime`), looking at cancel every 250 ms;
cancel SIGKILLs the child. Pause stops placing but not the child's unpacking. Progress is the
share of the archive file read so far.

- An extract is never a helped job (`wants_helper`): the job child has no runtime to start the
  archive child and doesn't carry password prompts. Instead, sources on FUSE and network mounts
  are split into archive + entry by an `archives.split` helper call (2 s quiet limit), which also
  returns the archive's identity and size, so the job thread never stats the archive there.
- Password: first the one the files module keeps for this archive (`files/archive/unlocked.rs`,
  matched by dev, inode, size and mtime), then a `files.archive_password` prompt carrying the
  job's `window`.

## Archive edits (archive_edits.rs, archive_editing.rs)

- Verbs become `archive_edit` jobs in the admission check (`archive_edits::routed`): copy and
  move into an archive add, trash and delete of entries remove; `fileops.rename` and
  `fileops.new_folder` inside one build the edit directly. Every name in an edit is the
  archive's name as listed before the job (`Edit::touched`).
- The lane is the archive's dev + inode, so edits to one archive run one at a time. A new edit
  joins the job already queued for that archive (`Serving::coalesced`) unless the two touch the
  same name or one lies inside the other: those wait for their own rebuild. One rebuild, one
  exchange, one undo token for everything that joined.
- The job lists the archive again in a helper (the files index is another task's and may be
  stale), checks free space for the archive plus twice what is added, makes
  `.NAME.mars-part-JOB` beside the archive (journaled, removed however the job ends), copies
  the added items into `.mars-staged` inside it with the normal copy code, then compares the
  staged tree with the listing: the clash sheet is the copy's. Skip deletes the staged item,
  keep both renames it to a free number, replace leaves it (7z replaces by name; tar gets a
  remove rule for the old entry).
- The tools run in a helper child (files/archive/CONTEXT.md, "Edits"). Afterwards the job
  copies mode, times and xattrs of the old file onto the new one, fsyncs it,
  `renameat2(EXCHANGE)`s it in, and checks the file that came out is still the one read
  (dev, inode, size, mtime): if not, it exchanges back and fails with `changed`. The old
  archive goes to the Trash (`put_away_replaced`); the undo token is the new archive
  (`Placed`, trashed only while unchanged) plus the old one (`Trashed`, restored last).
- A move into an archive sends its sources to the Trash only after the exchange; undo brings
  them back.
- Passwords: the shared unlocked store first, then the job's prompt. A zip edit that only
  removes or renames copies entries raw and needs none. Adding to an encrypted zip, or any
  change to an encrypted 7z (solid blocks are repacked), checks the password by unpacking the
  smallest encrypted entry before the rebuild, so new entries never get another password. The
  password is kept for the new archive's inode after the swap.
- Not built: arriving rows for added entries, moving entries between folders of one archive
  or between archives (both answer `read_only`), edits on FUSE and network mounts.

## Not here yet

The space ask and offering paths inside archives on the clipboard.
