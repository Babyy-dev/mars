# trash

The Trash view's read side (INTERFACE 3.1n): every trash the user has, as file rows, and a
summary. Restoring, emptying and deleting forever are `fileops` jobs (`fileops.restore`,
`fileops.purge`); this module never changes a trash. Trash folder rules (which folder a top
uses, the ownership checks, the info format's writer) live in `files/trash.rs` and are reused,
not copied. `lookup` lends `fileops` the same rules: whether a path is one of the user's
trashes (found exactly as the listing finds them) and an item's original from its info file.

## Which trashes

- The home trash, plus one per entry of `/proc/self/mountinfo`, except `fuse.*` (gvfs, sshfs,
  rclone, the document portal), network file systems, virtual file systems and the mount
  holding the home trash (its files go to the home trash). `fuseblk` (NTFS sticks) is kept.
- A top's trash is found with `trash_folder_if_present`: the same lstat, owner, real-folder and
  sticky-bit rules as trashing, but nothing is ever created. A trash counts only when its
  `files/` and `info/` are real folders of the user's own, so `read_dir` never follows a link.
- Trashed items from a drive that is not connected simply don't show (user's decision,
  2026-11-23). Nothing is remembered about drives that went away.
- Every read of a trash (the first probe, a whole reread, a reread of changed names) runs in
  `spawn_blocking` under 2 s, one at a time per trash. A read past the limit marks that top
  `unavailable` in the summary; its thread is still awaited, and no second read of that trash
  starts until it ends, so a dead mount ties up one blocking thread, not the pool.

## Rows

- `id` and `path` are the trashed file's real path (`<trash>/files/NAME`), so `files.details`,
  `files.peek`, thumbnails and `files.folder` work on it unchanged. `name` is the original's last
  component: the trash NAME can be `a.txt.2` or a cut-down long name. The MIME type comes from
  the shown name.
- `trash`, `trash_name`, `device` and `inode` are what restore and purge need to find the item
  again and to refuse one that was replaced since the row was read (trash names are reused once
  a trash is emptied).
- An entry of `files/` without a readable info file is an orphan: listed, no original, no date.
  An info file without its entry is not a row.
- Non-UTF-8 trash names are counted in `skipped`, as `files` does; more than 100,000 items in
  one trash sets `truncated`.

## Info files are untrusted

- Read with `O_NOFOLLOW`, at most 64 KiB (a bigger one counts as unreadable).
- The home trash needs an absolute `Path`. A drive trash's `Path` is joined to its top
  (relative, as the spec says, or absolute), normalised lexically, and must stay strictly under
  the top; `..` escapes, NUL bytes, an empty path or the top itself give `original: null`. A
  stick written elsewhere can't aim a restore at `~/.bashrc`.
- `DeletionDate` is local time without a zone; it is read in the system zone (`jiff`), and a
  garbled one is `null`. Raw non-UTF-8 bytes in an unencoded `Path` become U+FFFD; writers that
  follow the spec percent-encode them.

## Zero idle cost

Nothing exists while no `trash.*` topic is followed. The first follower loads the MIME tables,
opens `/proc/self/mountinfo` for its `POLLPRI` notice (the kernel's "mount table changed"; the
poll itself re-arms it, no read needed) and arms the inotify watches; the last one leaving drops
all of it at once (no linger, unlike `files`). Results of reads that finish after that are
dropped by their epoch.

## Watching

- `files/watching.rs` `Watches` is shared: `info/` and `files/` of each trash are held, and a
  missing one waits on its nearest existing parent. A home trash made later (the first
  `files.trash`) and a drive's first `.Trash-$uid` are both seen that way.
- A missing drive trash is waited for only on a top the user can write to that is not `tmpfs`.
  Waiting means a watch on the top itself, which wakes the core for every file made there:
  `/run/user/$uid` gets one per caret move while typing (mars-caret), `/dev/shm` one per
  shared-memory buffer (browsers, screenshots). Nobody else can make the user's `.Trash-$uid`,
  and GLib refuses to trash on system mounts like these ("Trashing on system internal
  mounts is not supported"); a trash that does appear there later is found at the
  next mount change or the next first follower. One that already exists (`/tmp/.Trash-$uid`)
  is listed and watched as usual.
- Changes are coalesced 150 ms; a named change rereads only that item (the info suffix is
  stripped first), an overflow or a re-armed folder rereads the whole trash. Changes arriving
  while a read of that trash runs wait for it.
- A drive that leaves takes its watches with it on the mount notice; one that arrives is probed.
