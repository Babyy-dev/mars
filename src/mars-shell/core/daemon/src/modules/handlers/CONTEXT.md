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
(through the same levels and lineage; such a type has no parents). Text that is neither (a
relative path) has no default here, and spawn leaves it to the real xdg-open.

## Writing mimeapps.list

Only `$XDG_CONFIG_HOME/mimeapps.list` and the `{desktop}-mimeapps.list` beside it that already
sets the type (it would win otherwise). The file is kept as lines: only the changed keys are
rewritten, a missing key goes at the end of its group, a missing group at the end of the file;
comments, unknown groups and keys stay as they were. Written as `.NAME.mars-XXXXXX` beside the
target (same mode), fsynced, renamed over it, then the folder fsynced. A symlinked list is
written at its target, so a stowed list keeps its link.

## Tests

`tests.rs` builds temp XDG trees (no host lists). `associations_match_what_gio_answers_for_the_same_lists`
reads the fixed tree `daemon/tests/fixtures/handlers/gio` (apps, user, desktop-specific, system
config and system data lists, and the slice of shared-mime-info's aliases and subclasses those
types need) and compares default and recommended with `gio_mime.tsv` beside it. GLib takes an
app's types from `applications/mimeinfo.cache`, not from the desktop files, so the fixture
keeps that file too. `record_gio.sh` regenerates the cache and re-records the golden with
`gio mime TYPE` under those XDG dirs; run it after changing the fixture.
