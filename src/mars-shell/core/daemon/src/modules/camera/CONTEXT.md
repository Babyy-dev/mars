# camera (INTERFACE 3.1g)

The Settings > Camera page's core half. The camera itself is `src/mars-camera` (its README):
the monitor `mars-camera` holds a v4l2loopback device and runs `mars-camera-stream` while
anything reads it. Core never starts or stops either; it keeps the picture choices and reports
what the camera is doing.

## Two files, two owners

- settings.toml `[camera]` is the choice (`preset`, `fps`, `[camera.values]`,
  `[camera.presets."NAME"]` with the values and `fps`, `order`). Values are integers; a value
  missing or out of range reads as neutral or clamped, an fps not in the choices as 30.
- `~/.config/mars/camera.conf` (`key = value`, the state's `values` keys plus `fps`) is what the stream
  reads, at start and live while it runs; an fps change restarts the stream. Core rewrites it
  only when its text would change: at start (so a choice made while core was down still
  reaches the camera) and after each command. A dev core never writes it.
- The stream maps the page's keys to its elements (icamerasrc `ev`, `wdr-level`, `awb-shift-*`;
  vapostproc's). That mapping lives in the stream, not here.

## The monitor's state file

`$XDG_RUNTIME_DIR/mars-camera/state` (`on`, `stream` pid, `source`, `preview`, `switched_off`:
the camera key, Fn+F11, has the camera off for every app), written by the
monitor and replaced by rename, so the folder is watched, not the file. The folder is made by
the monitor and may not exist when core starts: the runtime dir is watched for it to come and
go, as vpn waits for its folders. No file means off.

## Usage, only while on

Nothing runs on a timer while the camera is off. While `on`, every 2 s:
- `/proc/PID/stat` utime + stime of the stream (all its threads), over clock ticks per second
  (`sysconf(_SC_CLK_TCK)`), as % of one core; VmRSS from `/proc/PID/status`.
- The whole package's watts from RAPL, through `util::package_energy::read_once` (the same
  socket and zones as Activity's meter), over the time between the two replies, not between
  the `/proc` reads. No reading: `watts` is null. It is the laptop's draw, not the camera's
  share; the page shows it as such.
- `usage` stays null until a second sample of the same stream pid: an fps change restarts the
  stream under a new pid, which starts over.

## Who else uses the camera

A process holds the loopback when one of its `/proc/PID/fd` links points at `/dev/videoN`, N
being the lowest `video*` under `/sys/devices/virtual/video4linux` (v4l2loopback's devices are
virtual; the real camera's nodes are not). Programs whose `comm` starts with `mars-camera` are
the monitor and the stream (`comm` is cut at 15 bytes). A browser reads the camera from a child
process with an unhelpful name, so the holder's ancestors are matched against Hyprland's window
pids, and a window is named by its class's desktop entry. Rescanned on every state-file change
and every sample; Hyprland is asked only when someone holds the device.

All of `/proc` and `/sys` are read under `MARS_SYSROOT` for tests.

## Photos and clips (the Inbox's camera)

The ui shows the picture and holds the camera on through the monitor's `want` socket while its
viewfinder is open (`preview` in the state file); core only turns "now" into a file. Both read
the loopback as any app would, so the look and mirror are already in the frames.
- `gst-launch-1.0`, one process per capture (the program is found on `PATH`; tests put a fake
  first). A photo is one buffer to JPEG (measured 54 ms for 1920x1080). A clip is H.264 on the
  GPU (`vapostproc` scales to 720p in VA memory, `vah264enc` 2.5 Mbit/s, a keyframe every 60
  frames, 2 s at 30 fps) with AAC (`fdkaacenc`, 96 kbit/s; x264, avenc_aac and voaacenc
  aren't installed) from `pulsesrc`, in MP4: about 20 MB a minute, as WhatsApp and Telegram
  take it.
- A clip ends by SIGINT: with `-e` that sends EOS and mp4mux writes the index (`faststart`).
  Any other ending leaves a file nothing plays, so a clip dropped or killed is deleted, never
  kept.
- A clip lives only while someone can end it: it starts only with `preview` on, and is dropped
  as soon as the state file stops saying `on` and `preview` (the viewfinder closed, the ui
  died, the camera key). A clip that stops by itself is dropped and logged with gst's words.
- It records as `.Video ….mp4` and is renamed when kept, so a core that dies mid-clip (its
  children get SIGTERM) leaves a dot file that the next start of the module removes.
- `$XDG_CACHE_HOME/mars/camera/` (a dev or test core's scratch one), names a person
  recognises in a chat ("Photo 2026-11-21 01.30.12.jpg", " 2" on a clash). Before each capture,
  files there older than a day go: by then they were sent or abandoned.
- The clip reads the loopback, so it would show in `apps`: the running clip's pid is left out.
  By pid, not by being core's child: apps started through core's `spawn` can be its children
  too.
- A failure's `msg` is gst's first `ERROR: from element …: WORDS`, else its last stderr line.
