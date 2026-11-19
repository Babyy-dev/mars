# theme (INTERFACE 3.1)

## colors.css

The colours mars-theme writes to `$XDG_CONFIG_HOME/mars/theme/colors.css`, as
`{mtime, dark, colors}`. mars-theme replaces the file, so the directory is watched; a burst of
events is read once after 40 ms, and a missing directory (mars-theme never ran) is looked for
again every 30 s.

Parsing follows `shared/theme.py`: the fallback first, then the file; split on `;` and
newlines; `@define-color NAME VALUE`; the last definition wins. VALUE is the rest of the
statement, as GTK's CSS reads it, so `border_glow`'s `rgba(136, 192, 208, 0.682)` is kept
(Python's `Theme.color()` wants exactly three words and misses it). `dark` is
the media panel's rule: the luminance of `bg` under 0.5.

## settings.toml: core writes, mars-theme reads

`$XDG_CONFIG_HOME/mars/settings.toml` is the machine's own choice (untracked). Core is its only
writer: `[theme]` from `theme.set`, `[wallpaper]` from the wallpaper module, `[browser]` and
`[browser.site]` from the apps module, `[fonts.text]` and `[fonts.code]` from the fonts
module. mars-theme (Python, `mars/.local/share/mars/bin/mars-theme`) only reads `[theme] scheme,
accent`, `[wallpaper] file`, `[browser]` and `[fonts]` and renders every app's colours and fonts. Tables core doesn't know stay as they are,
comments included (toml_edit, not a re-serialised map). A write takes an flock on the
`~/.config/mars` folder (the file itself is replaced by rename, so its inode can't carry the
lock), so the theme and wallpaper modules never lose each other's table. A file that doesn't
parse is never overwritten: the command fails and says where.

## Schemes

One file per scheme in the repo's `theme/schemes/`, over `theme/base.toml`. The repo is found
as mars-theme finds it: `MARS_DOTFILES`, else the real path of
`~/.local/share/mars/bin/mars-theme` six levels up (it is a stow link into the repo). Both the
schemes folder and the theme folder (for base.toml) are watched, so a file added, edited or
deleted shows at once; a file that doesn't parse or lacks a role is skipped and logged.
`palette` in `theme.schemes` is the scheme's own; the accent choice replaces index 8 only when
recolouring (the ui does the same for its preview shader).

## theme.set: instant, then applied once

- The new `theme` state is computed in core the way mars-theme computes colors.css (base +
  scheme `[colors]`/`[terminal]` merged, a key in both is an error, names resolve through
  references (`name/AA` is that colour at an alpha), the accent choice replaces `accent`
  by reference; `.css` writes `#RRGGBB` or `rgba(r, g, b, a)` with a as Python's `{:.3g}`), rendered from the repo's own
  `templates/colors.css` and parsed by the same parser as the file. So the published colours
  equal what colors.css will hold, and the read-back is a no-op (`Shown` drops a state equal
  but for `mtime`). A test runs the real mars-theme (`render`, HOME in a temp dir) to hold this.
- mars-theme reads settings.toml when it starts, so two overlapping runs end on whichever
  finishes last, not the last asked for. Every run goes through one applier task: requests that
  arrive while it runs are folded into exactly one more run. While runs are queued or running,
  colors.css events are ignored (an older run's file would flicker back); when the applier goes
  idle the file is read once.
- An apply first lets the wallpaper follow (`wallpaper::following`): when `[wallpaper]
  recolour` is on and `[wallpaper] made_for` (`HEX,...@STRENGTH`, what the current file was
  made with) differs from what it should be now (the chosen palette when `follow` is on, else
  the palette it was made for; `[wallpaper] strength` either way), the kept original is recoloured and written back only
  if `original` is still the same (a `wallpaper.set` may have replaced it meanwhile). The
  replaced file is deleted after mars-theme succeeded. Then mars-theme runs, once for both.
- `wallpaper.set` asks `theme.apply` and replies when that run is done.

## Trying before saving

settings.toml is the saved choice; a tried one lives in `<core dir>/trial-settings.toml`
(`trial.rs`), so it is gone after a reboot and both modules (and mars-theme, through
`MARS_THEME_SETTINGS`) see the same choice. Every read of "the choice" is of the file in effect
(the trial when there is one). Each apply gives mars-theme a snapshot of it
(`applying-settings.toml`): `settings.save` removes the trial file and must not pull it out
from under a run already reading it. A file in the wallpaper folder is kept while either file
names it. The theme module watches the core dir for the trial file, so a trial started by the
wallpaper module shows `trying` too. The settings module reverts when the Settings process it
started exits with a trial on, and at start when a trial file outlived its window.

## A scheme picked with its wallpaper

`theme.try|set {wallpaper: true}` publishes the colours at once but holds the apply: the
wallpaper module picks the picture (`wallpaper.for_scheme`: favourite, else the first catalog
picture, else none) and places it without applying, and only then does one apply run, so the
screen changes once. A task of the theme module waits for that, so its commands keep flowing
while a picture downloads; the reply says `changed`, `kept` or `unavailable`.
