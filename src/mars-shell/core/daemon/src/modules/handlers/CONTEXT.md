# handlers: which app opens a file

Interface: INTERFACE.md 3.1o. Apps come from `util::desktop::installed_apps()` (the one
`.desktop` reader; `Entry.mime_types` is its `MimeType=`, `Entry.data_dir` the data dir the
winning file came from). Types and their parents come from `files::mime::MimeDb`.

## Lookup (XDG MIME Apps spec 1.0.1, resolved as GLib 2.90 resolves it)

- Levels, highest first: `$XDG_CONFIG_HOME`, each `XDG_CONFIG_DIRS` entry, then each data dir's
  `applications/` (`$XDG_DATA_HOME` first). In each level, `{desktop}-mimeapps.list` for every
  `XDG_CURRENT_DESKTOP` entry (lowercased) comes before `mimeapps.list`. GLib puts the user's
  data dir before the system config dirs; the spec's order is used here and the two only differ
  when `/etc/xdg` and `~/.local/share/applications` both carry a list.
- Keys and `MimeType=` values are compared after unaliasing (`MimeDb::canonical`).
- For the type and then each ancestor (`MimeDb::lineage`, breadth first), as GLib's
  `g_app_info_get_default_for_type` does: the `[Default Applications]` ids of every level, then
  that type's associations; the first one installed that takes files is the default. So an
  explicit default for `text/plain` loses to an app that declares `text/x-python` for a Python
  file, and wins when nothing declares it.
- Associations, per level: its `[Added Associations]` ids (unless blocked), then its
  `[Removed Associations]` ids join the block list, then (data levels) the entries from that
  data dir declaring the type, minus blocked. So a removal blocks its own level and lower ones,
  never a higher Added; the block list carries on into the ancestors, as GLib's does.
- `mimeinfo.cache` is never read; the desktop files' `MimeType` stand in for it. GLib reads the
  cache, which lists each type as written (sorted), so an app declaring an alias
  (`audio/x-flac`) comes after the apps declaring `audio/flac`: the declared keys are sorted
  the same way.
- A type that would run (lineage holds `application/x-executable` or `application/x-desktop`)
  opens as its first `text/*` type; without one it has no default, so a downloaded program or
  `.desktop` file never runs on double click. Picking an app explicitly still works.

## The apps stamp

`all` and `list` both carry a stamp of the offered-apps list (`stamp_of`: a hash of the apps'
JSON, so it moves only when that answer would), so the explorer keeps one `handlers.all` answer
and refetches it only when `list` reports another stamp. It follows `installed_apps()`, which
rereads when an `applications` folder's mtime moves.

## Launching

`spawn::start_app_with_files` starts the entry as `spawn.app {files}` does (util/exec_line.rs,
as uwsm 0.27 did): `%f %F %u %U` expanded (one instance per file for `%f`/`%u`, `file:` URIs for
`%u`/`%U`), `Terminal=true` apps in a terminal, and arguments refused for an entry without a
field code, which is why such entries are never offered.

`spawn.open` asks `default_opening` (uri_opener.rs) for one URI: an absolute path or a local
`file://` URI goes by the file's type as above, any other `SCHEME:` by `x-scheme-handler/SCHEME`
(through the same levels and lineage; such a type has no parents). `file:/x`, `file:///x`,
`file://localhost/x` and any letter case of the scheme are one local path (util/file_uri.rs).
The answer is an `Opening`, so what may reach the real xdg-open is a matter of type:

- `App`: the default app, with the path or link.
- `ShowInFolder`: a file no app opens by default (an unknown ending, a program). spawn asks
  the file manager on the bus to show it selected in its folder (util/file_manager.rs:
  `org.freedesktop.FileManager1`, or the dev name the explorer serves outside the live
  profile). Only when nobody is there to ask does it start the default file manager on the
  folder, and with none set either it is `no_app`; a file manager that fails or doesn't
  answer is an error, not a second window. Such a file is never left to the real xdg-open,
  which picks by content: a web page saved as `received.bin` would reach the browser, and the
  never-runs rule above would be undone.
- `UnhandledLink`: a link whose scheme has no default. Only this goes to the real xdg-open.

Text that is neither an absolute path nor a link (a relative path, a `file:` URI of another
host) is refused with `bad_request`: xdg-open would read it as a file and pick by content. The
xdg-open shim (mars/.local/share/mars/shims) keeps the same rule: it runs the real xdg-open only
when the core can't be reached or the arguments aren't one path or link, never because the core
refused. The shell's own QML opens links with `spawn.open`, never `spawn.cmd ["xdg-open", ...]`,
which runs whichever xdg-open core's PATH finds first.

## Writing mimeapps.list

Only `$XDG_CONFIG_HOME/mimeapps.list` and the `{desktop}-mimeapps.list` beside it that already
sets the type (it would win otherwise). The file is kept as lines: only the changed keys are
rewritten, a missing key goes at the end of its group, a missing group at the end of the file;
comments, unknown groups and keys stay as they were. Written as `.NAME.mars-XXXXXX` beside the
target (same mode), fsynced, renamed over it, then the folder fsynced. A symlinked list is
written at its target, so a stowed list keeps its link.

## Default apps (Settings > Apps)

`roles.rs` maps each role to types and answers through the same lookup and writer: no list of
its own. A typed role shows its first type's default and recommended apps (`x-scheme-handler/http`
for the browser, so an editor declaring `text/html` isn't offered) and sets all its types in one
write. Images, video and music have no single type: each app declares its own slice of
`image/*` (etc.), so the pick sets exactly the family types that app declares and leaves the
rest as they were; the row shows the default most of the family's types (any app declares) have,
the common type's default on a tie. The shell's Files app
(`com.marslinux.files.desktop`) is offered for `inode/directory` because its entry declares it.

The terminal is not a MIME type. Its choice lives where xdg-terminal-exec (the reference
implementation of the proposed XDG Default Terminal Execution spec) reads it,
`xdg-terminals.list`, so everything opens the same one: `mars-app -t` (SUPER+Return) starts
`xdg-terminal-exec --print-id`'s entry and action (xdg-terminal-exec is a dependency, so no
fallback), core's `spawn.cmd {terminal}` with nothing to run does the same, and with a command
or folder, like `Terminal=true` entries, runs `xdg-terminal-exec` in a scope named after that
entry; GLib runs Terminal=true apps with it too. The current choice is asked of
`xdg-terminal-exec --print-id` (its own lookup, levels, fallbacks and cache), never resolved
here. `spawn` keeps the answer (`ChosenTerminal`) and asks again only when a
`[desktop-]xdg-terminals.list` it reads (config home and dirs, `DATA_DIR/xdg-terminal-exec/`)
changes mtime; a pick writes the user's list, so it moves that. A pick goes first in the
user's list with the entry's `new-…window` action (spawn's rule, `new_window_action`) when it
has one; the
other lines (fallbacks, `-id` exclusions, `/directives`) stay. `root/etc/xdg/xdg-terminals.list`
names Ghostty until the user picks; without it xdg-terminal-exec would take any installed
terminal (foot, the rescue one).

Ghostty and single instance: its entry and its `new-window` action both run
`ghostty --gtk-single-instance=true`. With an instance running, a second such process only asks
it for a window: `--working-directory` alone is dropped (the window opens in `$HOME` or the
focused window's folder), while `-e CMD` still runs, the folder honoured, in a process of its
own. Only `ghostty +new-window [--working-directory=D] [-e CMD]` (1.2+) carries both into the
running instance, and no entry or action has that Exec line. So a folder with nothing to run
(the launcher's "open in a terminal") runs `$SHELL` (else the passwd login shell, else
`/bin/sh`) through `-e`, which every terminal keeps the
folder for. The bare window (SUPER+Return,
`mars-app -t`) goes on the bus (`DBusActivatable`, `ActivateAction new-window`).

SUPER+B and SUPER+F are `handlers.new_window {mime}` for `x-scheme-handler/https` and
`inode/directory` (through `mars-core-ctl`; `mars-app -m` asks the same): the type's default
(as `list` answers) starts with its first `new-…window` action, or plainly without one. The
Files app needs no case of its own: its Exec line opens the explorer.

## Tests

`tests.rs` builds temp XDG trees (no host lists). `associations_match_what_gio_answers_for_the_same_lists`
reads the fixed tree `daemon/tests/fixtures/handlers/gio` (apps, user, desktop-specific, system
config and system data lists, and the slice of shared-mime-info's aliases and subclasses those
types need) and compares default and recommended with `gio_mime.tsv` beside it. GLib takes an
app's types from `applications/mimeinfo.cache`, not from the desktop files, so the fixture
keeps that file too. `record_gio.sh` regenerates the cache and re-records the golden with
`gio mime TYPE` under those XDG dirs; run it after changing the fixture.
