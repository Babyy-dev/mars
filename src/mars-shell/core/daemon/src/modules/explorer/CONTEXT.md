# explorer

The file explorer's window process and `org.freedesktop.FileManager1` (INTERFACE 3.1q). Facts
the code can't show.

## One process for every window, gone with the last

- `mars-ui --app files` loads `panels/explorer/ExplorerApp.qml`; each request opens new
  windows in it (no tabs). It is not the bar's process: a big folder or an image decode can't
  drop the bar's frames, an explorer crash can't take the bar down, and whatever its models,
  thumbnails and pixmap cache held is returned by exiting, which a shell that keeps its heap
  can't do.
- No linger: the process quits as its last window closes. The first window is a cold start
  of the process (measured in the explorer session's notes; pick a linger only if that shows).
- Started and watched with `settings::watched` (same lock-file adoption as Settings): a core
  restart adopts a running explorer, and the window process says `explorer.ready` again when
  it reconnects.

## Requests, ready and leaving

- Core can't see a client's subscriptions, so the window process says `explorer.ready` once
  connected (the ui client subscribes before it announces the connection). Until then
  requests are held; after 5 s they are dropped and logged, as a dead process would otherwise
  leave them forever.
- `explorer.leaving` comes as the last window closes, before `Qt.quit()`. Requests after it
  are held, and when the old process exits a new one starts for them. A request core sent
  before it saw `leaving` can still be lost (the gap is one socket round trip).
- The activation token of the request that starts the process goes to its environment
  (`XDG_ACTIVATION_TOKEN`); later requests carry `token` in the event.

## The last folder used

- `explorer.went` from the window process; kept in memory and written to
  `$XDG_STATE_HOME/mars/explorer-folder` (one line) off the module task. Read once at start.
- A request with nothing usable opens there; a path that is no longer a folder falls back to
  Home, a place location (`trash:`) is used as is.

## FileManager1

- A live core asks for the name unless `settings.toml` has `[files] file_manager = false`.
  Off, the module opens no bus connection and its state says `name: ""`. Dev and test cores
  always ask for `org.mars.DevFileManager1`.
- One session-bus connection for the module's life: it must own the name to be found. It costs
  one socket and no wake-ups.
- Asked for with `AllowReplacement | ReplaceExisting | DoNotQueue`: it takes the name from a
  file manager that allows it, and never waits in a queue. Nautilus doesn't allow it, so a
  running Nautilus keeps the name for that session. `mars/.local/share/dbus-1/services/
  org.freedesktop.FileManager1.service` starts mars-core.service for a request sent while
  nobody holds the name; `mars-files.desktop` is the folder handler (setup.sh sets it).
- Callers ignore errors, so every method returns at once and drops what it can't use (logged).
  `smb://`/`sftp://` URIs are matched to `$XDG_RUNTIME_DIR/gvfs` mount names (host, share, user,
  port); listing that folder runs off the bus task with a 2 s limit, and only when such a URI
  came. Decoded parts that are `.`, `..` or hold a `/` drop the URI.
- Paths that aren't UTF-8 are dropped: JSON can't carry them, and a lossy path names another
  file.
