# wallpaper

## GitHub

- Collections are GitHub repos (`OWNER/REPO`) or a folder in one (`OWNER/REPO/FOLDER`, for
  the big mixed collections that keep one folder per palette), listed with the git trees API
  (`/repos/OWNER/REPO/git/trees/HEAD?recursive=1`, one request for the whole repo; a folder
  keeps only the pictures under it). Without a token GitHub allows 60 requests an hour per
  address, shared with everything else on the machine, and answers 403 (or 429) past it; so
  each listing is kept in `$XDG_CACHE_HOME/mars/wallpapers/OWNER__REPO[__FOLDER].json` for 7
  days and read from there, loaded only for the reply.
- A picture belongs to a collection when its origin (`OWNER/REPO/path`) lies inside the
  collection's path; it is made for every scheme with such a collection. Core alone says so: the
  catalog and the favourites carry `origin` and `made_for`, and Settings only looks them up.
  Each scheme's collections come from the theme module's `theme.schemes` topic (its
  `wallpapers`), not the scheme files: the module keeps one `SchemeCollections`, replaced when
  it follows that topic changing (the `select!` polls it first, so a `wallpaper.for_scheme`
  sent right after a new scheme sees it). The theme's apply reads the topic once per run.
  Pictures themselves come from `raw.githubusercontent.com`, which has no such limit.
- A blob under 1 KiB in a picture repo is a Git LFS pointer (a text file naming the real
  object): raw.githubusercontent.com serves the pointer, `media.githubusercontent.com/media/`
  serves the picture. Its real size isn't in the tree, so `bytes` is null.
- `wallpaper.catalog` doesn't act: a dev core lists too (its cache is its scratch dir's).

## Recolour or not

One rule (`Fit::recoloured`) for every picture placed, picked by hand or by a scheme pick: one
made for the scheme in effect keeps its own colours, unless the wallpaper follows and an accent
other than the scheme's own is chosen (the picture would clash with it); any other picture,
"Yours" included, is recoloured. Callers don't send `recolour`. The `wallpaper` topic's
`recolours` is the rule's answer for each kind, so Settings' tiles show what a pick would give.
A scheme pick keeps the chosen accent, so with one chosen it recolours the scheme's own picture
too.
The rule is asked again on every apply, never stored: once a picture made for the scheme stops
being recoloured (the accent is cleared, or follow turned off) its original is shown, and
choosing an accent later recolours it. When it can't be asked (no `origin`, set before core kept
one; no theme folder; a scheme `theme.schemes` doesn't list) the picture stays as it is.
The topic's `recolour` is what is shown (`made_for` is kept exactly while the file is a
recolour), not the rule: with follow off, a picture placed as made for one scheme stays its
original after a switch to another scheme, though the rule now says "recolour".
Every write of `[wallpaper]` also drops `recolour`, a key callers used to send and core
stored, so a stale one goes the next time the table is written.

## Files

- `~/.local/share/mars` is a stow-folded link into the dotfiles repo, so nothing core writes may
  go there: pictures live in `$XDG_STATE_HOME/mars/wallpaper/` (a real folder). An acting core
  moves the saved and tried pictures from the old `$XDG_DATA_HOME/mars/wallpaper` once, rewrites
  the settings files' paths, deletes the old folder and applies so mars-theme relinks.
  The caches (`~/.cache/mars`), settings.toml (`~/.config/mars`) and core's runtime dir are
  real folders, not links.
- Everything lives in `$XDG_STATE_HOME/mars/wallpaper/`: the original (`STAMP-original.png|jpg`,
  named by its content, not its URL) and, when recoloured, `STAMP.jpg`. Every set or follow
  makes new names: mars-theme restarts swaybg only when its link's target changes, so reusing
  `current.jpg` would leave the old picture on screen. The previous files are deleted only after
  mars-theme succeeded, and an acting core deletes any other file there at start, so only the
  one wallpaper in use stays on disk. A picture the user chose is copied in; their file is never
  touched.
- Downloads go through curl to a file (`mars_fetch::download`, shared with sounds: `--max-filesize`
  40 MB here, https only, redirects too), not through `mars_fetch::http`, which holds bodies in memory.

## Recolouring is a child process

`mars-recolour` (its own crate, `core/recolour`) decodes, recolours and encodes in a process of
its own: a decoded 4K picture is 30+ MB, and a resident core's allocator would keep that heap
after the work. The child returns it to the system as it exits. The formula is
`core/recolour/src/recolour.rs` (σ 42/255, nearest boost 0.6, luma kept 0.55, strength 0.85 by
default); `ui/shaders/recolour.frag` must match it.

## Depth maps

Words as in the glossary (Wallpaper). `mars-depth` (crate `core/depth`, its `CONTEXT.md`) works
out the depth map of the saved wallpaper, in a child process for the same reason as the
recolour, with the model the depth module keeps.

- It runs on core's own originals only (in the wallpaper folder), named by the stamp:
  `STAMP-depth.png` (the map) and `STAMP-depth.json` (the facts). A follow or recolour keeps
  the original, so it keeps the map. Only a core where both `wallpaper` and `depth` may act
  runs it (`depth_maps::may_run`): with `depth` observing, nothing would keep the model.
- The module follows the `depth` topic rather than being told: `off` means Depth effects are
  off, `ready` that the model is there, anything else that it is coming. Whenever that topic,
  the settings files or the set queue change, the module catches up: with the feature on, the
  model ready, the set queue drained and no facts for the saved original, it starts a run; a
  run for any other picture, or any run once the feature goes off, is stopped: the child is
  killed and reaped before its parts are removed, so no late write leaves one. A tried picture (`wallpaper.try`, `theme.try`) gets no run: saving the trial makes
  it the saved original, and a revert brings back one that has its map or catches up. Waiting
  for the queue keeps a run from competing with an apply.
- `mars-depth` runs in background.slice (`util::placed_in_background`, as helpers do, scope
  `mars-core-depth-PID`): it is never waited on, while a recolour is, so a recolour stays in
  core's cgroup. Both get the parent-death signal (`mars_fetch::stop_with_core`, which also
  ends a child whose core died before the signal was set): core's unit has
  `KillMode=process`, so a restart would leave them.
- Each run writes parts named by its run number (`STAMP-depth.png.N.part`), so a stopped run
  removing its own parts never touches a newer run's. The map and then the facts are renamed
  into place only after it succeeded and its facts parsed; if the facts' rename fails the map
  goes too. Facts that can't be read, facts whose map is missing, and facts made by another
  model count as missing: both are removed and the picture runs again. The facts name the
  model by its file's stem (`mars-depth` takes it from `--model`), so the model store's file
  name is the one source of the id.
- A failed run (a non-zero exit, or output that can't be read) is remembered in memory, not on
  disk, until the next `depth` topic event: each is a change, even when an off and on were
  coalesced into one `ready`, so switching off and on retries it, and so does a core start. A
  child killed by a signal (oomd on background.slice) is not remembered: it counts as stopped
  and runs again at the next catch-up.
- The files go with their original (`following::removed_if_unused`, the original first). The
  theme module calls that outside the set queue, so a run can finish after its original is
  gone: a run checks the original after renaming its files into place and removes them if it
  is gone. Either the run sees it gone or the removal comes later and takes the files. The
  start-up sweep keeps only the depth files of a picture in use, so parts and orphans left by
  a crash go there.
- `depth` in the topic is worked out at each publish from the `depth` topic, the files on disk
  and the remembered failure (`depth_shown.rs`): `ready`/`flat` with `file` whenever this
  model's facts and map are there; else, on a core that may run and for the saved original, `failed` (the model
  failed, or the run failed) or `working` (the model is coming, or a run is going or waits for
  the queue). It is null while the feature is off, for a tried picture without a map, for a
  picture core didn't place (the theme's own), and on a dev core with no map on disk: that
  core never runs, so `working` would never end. A run's seconds and peak resident memory come
  from its facts and are logged.

## Order

`wallpaper.set` runs one at a time in arrival order; catalog, choose, follow and thumbs answer
meanwhile. Applying (mars-theme and the follow-recolour) belongs to the theme module's applier
(theme/CONTEXT.md); `following.rs` is the part of it that touches this folder.

## Thumbnails

`wallpaper.thumb` asks wsrv.nl, a public image resizer, for a 480×300-covering JPEG (a
300×188 tile at 1.6x) of the picture: about 12 KB where the picture is 1-30 MB. When it fails
(down, refused, or a host it can't reach, such as GitHub's LFS host), core downloads the whole
picture with the same curl limits as a set and `mars-recolour --cover` shrinks it here, so the
resizer only makes thumbnails fast and nothing depends on it. Either way the thumb lands in
`$XDG_CACHE_HOME/mars/wallpapers/thumbs/<sha1 of url>.jpg`. Asking again touches the file's
mtime, which mars-cleanup's job `wallpaper-thumbnails` reads to bound the folder (7 days, 10 MB,
about 800 thumbs). At most eight downloads run at once.
