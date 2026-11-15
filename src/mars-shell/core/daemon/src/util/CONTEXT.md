# Shared helpers for modules

## Python's rules (py.rs)

Ported logic depends on CPython's text and number rules, so they are copied exactly for the
inputs that reach them: `str.isspace()` includes U+001C..U+001F; `splitlines()` breaks on \n,
\r, \r\n, \v, \f, \x1c, \x1d, \x1e, \x85, U+2028 and U+2029 with no empty last piece;
`int()`/`float()` take surrounding whitespace, one sign, and single underscores between digits
(Python also takes other scripts' digits and has no upper bound; neither reaches the sysfs
values and files read here, and an int past i64 is None); `float()` takes `inf`, `infinity` and
`nan` in any case; `round()` halves to even; `//` and `%` floor, the remainder taking the
divisor's sign; `sum()` of floats is Neumaier-compensated since Python 3.12, so it can differ
from a plain loop in the last bits; Rust's `{:.N}` rounds the exact binary value with halves to
even, as CPython does. `now_s` and `mono` stand for `time.time()` and `time.monotonic()` (which
stops in suspend) in ported logic.

## which (which.rs)

Python's `shutil.which` on Linux: a name with a directory part is checked as is; otherwise each
directory of `PATH` in order, once each (unset: `/bin:/usr/bin`, CS_PATH; set but empty:
nothing; an empty entry: the current directory); the first that exists, is executable by the
real uid and isn't a directory.

## Desktop entries (desktop.rs)

As `Gio.DesktopAppInfo.new(id)` finds them (`shared/apps.find` in the Python): the first data
dir (`XDG_DATA_HOME`, then `XDG_DATA_DIRS`) with `applications/ID`, or the id's dashes as
folders (`a-b-c.desktop`, `a/b-c.desktop`, `a/b/c.desktop`, `a-b/c.desktop`; the first four
dashes). The first file found decides, as GLib's index does. GLib refuses an entry that isn't
`Type=Application`, is `Hidden`, or whose `TryExec` or `Exec` program isn't installed (or whose
Exec doesn't parse as `g_shell_parse_argv` would).

- `all` is `Gio.AppInfo.get_all()`: each id once, from the first data dir that has it (a Hidden
  one there hides the app), in dir order then path order. Gio's own order is its index's hash
  order; this one is stable.
- The display name is `X-GNOME-FullName`, else `Name`, localized as GLib picks the language:
  `LANGUAGE`, else `LC_ALL`, `LC_MESSAGES`, `LANG`, each with its variants
  (`de_DE.UTF-8` → `de_DE.UTF-8`, `de_DE`, `de.UTF-8`, `de`), then `C`.
- The icon is `GIcon.to_string()`: a path as is, a theme name without `.png`/`.xpm`/`.svg`.
- `executable` is `get_executable()`: Exec's first space-separated word.
- `should_show` is GLib's: not NoDisplay, and shown in `XDG_CURRENT_DESKTOP`.

## D-Bus object managers (objmgr.rs)

A read-only mirror of a service's object manager (iwd and BlueZ on the system bus), as Gio's
`DBusObjectManagerClient` keeps one for the Python: every object's interfaces and properties,
kept current from InterfacesAdded, InterfacesRemoved and PropertiesChanged, and started over
when the service's name changes owner. A burst of signals within 5 ms is one update.

- Strictly a reader: the only methods it calls are GetManagedObjects (and the bus's own
  NameHasOwner), always with NO_AUTO_START, so a service that isn't running isn't started by
  asking. It registers nothing on the bus. Proxies cache nothing and follow no signals.
- Invalidated properties are dropped from the copy, as GDBusProxy does without
  GET_INVALIDATED_PROPERTIES.
- `DBUS_SYSTEM_BUS_ADDRESS` (the tests' private bus) wins over the system's.

## inotify (inotify.rs)

Reads until EAGAIN so one wake-up returns every event the kernel has.
