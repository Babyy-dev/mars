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

`$XDG_RUNTIME_DIR/mars-camera/state` (`on`, `stream` pid, `source`, `preview`), written by the
monitor and replaced by rename, so the folder is watched, not the file. The folder is made by
the monitor and may not exist when core starts: the runtime dir is watched for it to come and
go, as vpn waits for its folders. No file means off.

## Usage, only while on

Nothing runs on a timer while the camera is off. While `on`, every 2 s:
- `/proc/PID/stat` utime + stime of the stream (all its threads), over clock ticks per second
  (`sysconf(_SC_CLK_TCK)`), as % of one core; VmRSS from `/proc/PID/status`.
- The whole package's watts from RAPL `intel-rapl:0/energy_uj` (wrapping at
  `max_energy_range_uj`). Root-only on some kernels: then `watts` is null. It is the laptop's
  draw, not the camera's share; the page shows it as such.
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
