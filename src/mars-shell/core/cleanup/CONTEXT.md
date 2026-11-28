# mars-cleanup

The one program that deletes from cache folders. Producers only write their caches; a daily user
timer runs this at idle priority to bring each job's folder back within its limits
(`~/.config/mars/cleanup.toml`, per-machine overrides in settings.toml `[cleanup.<name>]`).

- A job's folder must be relative to the cache folder, with no `..`: that check is the boundary
  that keeps a bad config line from deleting anything outside `$XDG_CACHE_HOME`. The job's own
  folder must be a real folder (a symlink there is an error, not followed); the path above it is
  taken as the user set it up.
- Last used is the later of atime and mtime. `/` is mounted relatime, so a read moves atime at
  most once a day, and producers mark a reuse by touching either time. mtime alone would evict a
  thumbnail shown every day; atime alone would evict everything on a noatime mount.
- Sizes are allocated blocks (`st_blocks` x 512), not lengths: the limits are about disk space,
  and a folder of small files takes several times its total length.
- A file used within the grace hour is never removed (a file still being written, one a producer
  just handed out), but it still counts, so a job can end a run over its limits.
- Right before each delete the file is looked up again and kept if it was used or replaced since
  the survey. Paths are unlinked by path, not through folder descriptors, so a process of the
  same user swapping a sub-folder for a symlink mid-run could redirect a delete; accepted, since
  only the user's own processes can do that.
- A sub-folder that can't be read fails the job but not the run: the rest is still pruned, and
  leaving it out only undercounts, which deletes less, never more.
- Only folders this run emptied are removed, compared against the mtime seen in the survey (the
  run's own deletes bump it). An empty folder a producer made stays.
- A broken settings.toml stops the whole run instead of running the defaults: an override may
  have raised a limit, and the defaults would delete what the user chose to keep. An override
  naming no job only warns: a renamed job must not fail the timer every day.
