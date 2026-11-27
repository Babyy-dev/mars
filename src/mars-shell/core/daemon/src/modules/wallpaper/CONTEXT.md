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
  collection's path: that is how a favourite counts as made for its scheme (no recolour), in
  core and in Settings alike. Pictures themselves come from `raw.githubusercontent.com`, which has no
  such limit.
- A blob under 1 KiB in a picture repo is a Git LFS pointer (a text file naming the real
  object): raw.githubusercontent.com serves the pointer, `media.githubusercontent.com/media/`
  serves the picture. Its real size isn't in the tree, so `bytes` is null.
- `wallpaper.catalog` doesn't act: a dev core lists too (its cache is its scratch dir's).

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
- Downloads go through curl to a file (`util::download`, shared with sounds: `--max-filesize`
  40 MB here, https only, redirects too), not through `util::http`, which holds bodies in memory.

## Recolouring is a child process

`mars-recolour` (its own crate, `core/recolour`) decodes, recolours and encodes in a process of
its own: a decoded 4K picture is 30+ MB, and a resident core's allocator would keep that heap
after the work. The child returns it to the system as it exits. The formula is
`core/recolour/src/recolour.rs` (σ 42/255, nearest boost 0.6, luma kept 0.55, strength 0.85 by
default); `ui/shaders/recolour.frag` must match it.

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
mtime; a sweep deletes thumbs not asked for in 7 days, then the least recently asked for until
the folder holds 10 MB (about 800). It runs at start, a minute after new thumbs, and when the
oldest one expires. At most eight downloads run at once.
