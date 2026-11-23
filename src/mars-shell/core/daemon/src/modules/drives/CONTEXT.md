# drives

Drives, card readers, internal data partitions and connected network shares (INTERFACE 3.1p).
Facts the code can't show.

## Two lists of the same thing, for now

`files.places` still builds its own Devices section from `/run/media/$USER` and the gvfs
folder names. The picker moves to `drives.list` after its column work; until then both exist
and must name gvfs mounts the same way, which is why shares reuse `files::places::gvfs_device`.

## Zero idle cost

Nothing exists while no `drives.list/*` topic is followed: the first follower opens the
system-bus connection (the UDisks2 mirror) and a session-bus match on gvfs's
`org.gtk.vfs.MountTracker` signals; the last unfollow closes the system connection
explicitly (`Connection::close`), because the mirror's task only notices a dropped receiver
on the next UDisks2 signal, which on a quiet system may never come. Commands open their own
short-lived system connection, so they work whether or not the list is followed.

The list is first published once UDisks2's first answer is in (or there is no UDisks2), so a
new follower's first rows are never an empty stand-in; gvfs shares join when `gio` answers.

## UDisks2

- Its ObjectManager lives at `/org/freedesktop/UDisks2`, not `/` (`objmgr::mirror_at`).
- The mirror reads with `NO_AUTO_START`: if nothing has activated udisksd yet, the list has
  no UDisks2 rows until something does. Every desktop session starts it through gvfs's
  volume monitor; commands do auto-start it.
- `HintSystem` is true for every non-removable drive's partitions, so it can't tell a data
  partition from the root. System partitions are recognised instead by being mounted outside
  `/run/media`, `/media`, `/mnt` (root, `/boot`, `/home`, swap has no Filesystem), or by
  partition type (EFI system, BIOS boot, Windows recovery and reserved). An unmounted
  internal partition shows, and mounting it asks for admin through polkit (the shell's own
  polkit agent shows the sheet). A non-live profile passes `auth.no_user_interaction`, so a
  test can never start a polkit or PAM conversation (failed ones lock the account).
- An unlocked LUKS partition shows as its cleartext device (whose `Block.Drive` is `/`; the
  drive comes through `CryptoBackingDevice`). A locked one shows with `locked` and no verbs:
  unlocking is not in v1.
- Safely remove: unmount cleartext devices before the partitions under them, lock unlocked
  LUKS partitions, then `Drive.Eject` when `Ejectable`, then `Drive.PowerOff` when
  `CanPowerOff`; PowerOff refuses while any block of the drive is in use. The first failed
  step stops the rest.
- `DeviceBusy` comes back as `busy` with `detail.apps`: command names of the user's own
  processes whose cwd or an open fd is under one of the mounts (`/proc`, 200 ms budget;
  `readlink` only, never a stat on the target).
- Wave 2 seam: the file-ops engine's "a copy is running on this drive" check belongs at the
  top of `Udisks::release`, which every unmount and eject goes through.

## Network shares: gio in a child

`gio mount` runs as a short-lived child (no GIO in core's address space, nothing resident
after it exits). gvfsd's own D-Bus API (`org.gtk.vfs.*` mount operations) is private and moves
with gvfs releases; the MountTracker signals used for the list are the one stable part.

- Prompts are read from its stdout with `LC_ALL=C` (they're translated otherwise): `User`,
  `Domain`, `Password`, each ending in `": "` with no newline, `User [default]: ` when gio has a
  default. Answers go to stdin; secrets never reach argv (`/proc/PID/cmdline` is world-readable)
  or the log (`cmdlog.rs` redacts `drives.connect` `password`).
- A prompt with no answer in the command, or the same prompt twice (a wrong password), is
  `needs_login` with `detail {asks, again}`; the child is killed when the command ends
  (`kill_on_drop`). An unknown prompt (an sftp host key question) waits until the 20 s limit.
- The new share's path is the one new name under `$XDG_RUNTIME_DIR/gvfs` after gio exits.
- Lists read only the names under the gvfs folder (that folder is gvfsd-fuse's own root and
  answers from memory); nothing inside a share is ever stat'ed. A dead server would hang a
  stat for minutes in uninterruptible sleep. Free space is probed for UDisks mounts only, off
  the module task, one probe per mount; a probe past 2 s marks the row `busy` until it returns.
- Disconnect: `gio mount -u`, 10 s, then `gio mount -u -f`, 10 s, then `stalled`.
