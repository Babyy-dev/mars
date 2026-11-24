# portal: FileChooser and Request

The Settings backend is in `modules/CONTEXT.md` ("portal"). This file covers the
`org.freedesktop.impl.portal.FileChooser` backend, served on the same connection and path
(`/org/freedesktop/portal/desktop`), and the `org.freedesktop.impl.portal.Request` object it
exports at each call's `handle` until the call returns. The picking itself is the `files`
module's `files.pick` (INTERFACE 3.1l); this module only translates.

## Calls run side by side (zbus 5.19, checked 2026-11-22)

zbus's object server reads the connection's messages in one task, and for an interface built
with `#[zbus::interface]` (whose `spawn` defaults to true) runs each method call in its own task
on the tokio runtime. A call holds its interface's read lock while it awaits, so methods take
`&self` only: a `&mut self` method would queue behind a waiting `OpenFile`. Different
interfaces and objects have their own locks. So an `OpenFile` waiting minutes for the user holds
up neither a `Settings.Read`, `portal.pulse`'s signals, a second request, nor the `Close` on its
own Request. `tests.rs` checks this: a Read answered while an OpenFile waits, two requests waiting
side by side (both fail with `spawn = false` on the interface).

## The translation

- OpenFile: `directory` → mode `folder`, else `open`; `multiple`; `filters` a(sa(us)) →
  `[{name, patterns: [{glob}|{mime}]}]` (kind 0 glob, 1 MIME, other kinds dropped);
  `current_filter` → its index in `filters`, appended when absent (as GTK does);
  `current_folder` ay (NUL-terminated) → `folder`; `accept_label` → `accept` as given (`files`
  strips the mnemonics). Paths that aren't UTF-8 are dropped (the args are JSON).
- SaveFile: `current_name` → `name`; `current_file` → `file`, and its folder and name win over
  `current_folder` and `current_name`.
- SaveFiles: mode `save_many`, `files` aay → `names` (lossy UTF-8). Core answers one path per
  name, already joined to the chosen folder.
- `choices` a(ssa(ss)s) go through as arrays `[id, label, [[id, label]], default]`, in every
  method; the picker's footer shows them and core answers `[[id, value]]`, one pair per choice
  (INTERFACE 3.1l: unknown ids dropped, a value the choice doesn't take becomes its initial one).
- `modal` and `parent_window` are ignored: the picker is a window centred on the focused output.
- The pick's `pick` field is the handle path: `files.pick_cancel {pick}` names it on `Close`.
- `app`: `{id}`, xdg-desktop-portal's `app_id` (1.22 fills it for host apps from the systemd
  scope core's spawn makes, as uwsm-app's did), left out when empty; `files` names it (INTERFACE 3.1l).
- The args and answer are `util::file_chooser::PickArgs` / `PickAnswer`, the one shape every
  caller of `files.pick` sends.
- Results: `uris` (`file_uri::uri_of_path` of each path), `current_filter` the chosen filter as
  the app gave it, `choices` when the app offered any, `writable` true.
- Response 0 chosen; 1 `canceled`; 2 anything else: `Close` (the app went away), no ui within
  10 s (`unavailable`), the files module gone (`internal` or a dropped reply).
