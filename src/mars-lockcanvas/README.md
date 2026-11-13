# mars-lockcanvas

hyprlock with one more widget, `canvas`: a picture that another program draws and keeps redrawing. hyprlock can't animate its own widgets, so the lock screen's Now Bar (mars-media) is drawn this way: the spring from pill to card, the live wave, the lyrics gliding.

hyprlock still does all of the locking and unlocking (PAM, fingerprint). The canvas only shows pictures and passes on where the pointer is.

## How it's used

```
canvas {
    path = $XDG_RUNTIME_DIR/some.sock   # a unix socket the drawing program listens on
    size = 600, 300                     # in the screen's own pixels
    position = 0, 80
    halign = center
    valign = bottom
}
```

hyprlock connects to the socket, and retries every second while nothing listens there or after the program drops it. The program may serve one canvas only (hyprlock makes one per screen, headless outputs included) and turn the others away; they keep asking once a second. Both sides then send lines:

- the program sends `buffer <file>` once (frames are in this file, which hyprlock maps read-only), then `frame <offset> <w> <h> <stride>` for each new frame (cairo ARGB32, premultiplied), or `hide`.
- hyprlock sends:
  - `hello <w> <h>` on connecting.
  - `done <offset>` once a frame is on the GPU, so its memory can be reused.
  - `down` / `move` / `up <x> <y>` for the pointer, in canvas pixels from its top left.

The socket is read on a thread of its own. Frames reach the GPU on hyprlock's main thread, through its timers, never from a signal handler. Frames arriving faster than hyprlock shows them are skipped, and their memory is handed straight back.

Measured in a nested Hyprland with a 600×300 canvas at 60 fps: 3.6% of a core for hyprlock.

## Files

- `canvas.patch`: the widget (`src/renderer/widgets/Canvas.*`) plus small hooks:
  - the config's `canvas` category
  - creating the widget in the renderer
  - passing pointer presses, motion and releases to it in `CHyprlock::onClick` / `onHover`
- `build.sh` builds the same hyprlock version as the system's `/usr/bin/hyprlock`, with the patch, into `~/.local/share/mars/plugins/hyprlock/hyprlock`. It does nothing if that build is already of this version and this patch.
- `mars-lockcanvas.path` (in `mars/.config/systemd/user`) runs `build.sh` whenever pacman updates hyprlock, so the build follows Arch's.
- `mars-screen-lock` runs this build if it's there and starts, and the system's hyprlock otherwise. Stock hyprlock logs the `canvas` blocks as unknown and ignores them, so the lock screen keeps working, just without the canvas.

## When a hyprlock update breaks the patch

`build.sh` sends a notification and keeps the previous build. That build still locks fine; it's just a version behind. To update the patch:

1. Clone the new tag.
2. Apply `canvas.patch` and fix the hunks that fail (usually one of the hooks moved).
3. Write the new diff back here: `git diff -- src > canvas.patch`, with the new files added via `git add -N`.
4. Run `build.sh`.

To test without touching the real lock screen, run a nested Hyprland and lock only that:

```sh
Hyprland -c some-minimal.conf &   # opens as a window; note its WAYLAND_DISPLAY (wayland-2, ...)
WAYLAND_DISPLAY=wayland-2 ~/.local/share/mars/plugins/hyprlock/hyprlock -c test.conf
kill -USR1 <its pid>              # unlocks it
```

## Removing it

```sh
systemctl --user disable --now mars-lockcanvas.path
rm -r ~/.local/share/mars/plugins/hyprlock
```

`mars-screen-lock` then falls back to the system's hyprlock by itself.
