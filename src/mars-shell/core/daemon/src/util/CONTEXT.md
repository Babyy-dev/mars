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

## Steam's files (steam/)

Installed apps, library folders and app kinds, shared by the launcher and game mode: its own
CONTEXT.md.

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

## Loading C libraries (dynamic_library.rs, libinput.rs)

Libraries the core uses only sometimes (libinput, libudev, libasound) are dlopened, not linked:
no build dependency, a missing library is an error a module logs, and a module that is off
keeps nothing loaded (dlclose on drop). `libinput.rs` holds what `gesture` and `clicks` share:
the open/close callbacks that open devices ourselves (the `input` group is the access), a path
context for one device and a udev context for a seat, and events that are destroyed on drop.
Each module looks up the functions for its own events with `Libinput::symbol`.

## Kernel uevents (uevent.rs)

The kernel's own broadcasts on a netlink socket (group 1, open to any user; udev's re-sent
copies are group 2). A message is `ACTION@DEVPATH` then `KEY=VALUE` fields, NUL-separated.
power waits for one carrying a needle; sounds reads every message of a burst. An overflow
(ENOBUFS: the kernel dropped some) ends a read.

## Downloads and caches (download.rs, recently_used.rs)

curl to a file, https only, with a size cap: the callers say what a failure means to the user.
A cache file's mtime is its last use; the sweep deletes the ones past their time and says when
the oldest kept one expires, so a cache is swept only while it has files.

## Time asleep (clock.rs)

`time_asleep` is `CLOCK_BOOTTIME − CLOCK_MONOTONIC`: how long the machine was suspended since
boot. It grows only across a sleep, so a jump between two looks means the machine slept.

## QR codes (qr.rs)

`qrencode` (packages.txt) at error correction M with no margin, one character per module (its
ASCII output draws each module two characters wide). The quiet zone is the ui's: `QrTile` pads
the code by at least four modules. The hotspot's share code, the inbox's link codes and
mars-link's pairing code all come from here.
