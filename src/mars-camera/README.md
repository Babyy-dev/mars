# mars-camera

The laptop camera, the same one for every app. Apps open a v4l2loopback device ("Built-in
Camera"); `mars-camera` holds it and turns the real camera on only while an app is reading
it, so the sensor, its light and Intel's processing are off the rest of the time. With no app
reading, it's one sleeping process of a few MB.

The Galaxy Book Pro (940XHA) has an OV02E10 sensor behind Lunar Lake's IPU7. The kernel's
staging driver captures the raw Bayer frames; turning them into a picture is the IPU7's
processing unit (psys), which needs Intel's driver and Intel's camera HAL. Without them,
libcamera does that work in software on the CPU, which leaves the picture grainy and
flat: no real denoising, no lens shading, no tone mapping. mars-camera uses Intel's path
where it can and libcamera where it can't.

## Pieces

- `monitor.c` → `mars-camera` (mars-camera.service): finds the loopback device, keeps it
  open for writing with a black frame, and waits for v4l2loopback's client-usage event
  (an app started or stopped streaming). On a start it runs `mars-camera-stream` for the
  chosen source (below) and hands its frames over to apps through the gated handover;
  1.5 s after the last user stops it ends every stream. A stream that fails is started
  again after 2 s while someone still wants it; one that was ending when a user came back,
  or that left to restart (a new `fps`), starts again at once.
  - Settings' preview is a user too: it holds a connection to the unix socket
    `$XDG_RUNTIME_DIR/mars-camera/want` while it shows. Nothing is sent either way.
  - `$XDG_RUNTIME_DIR/mars-camera/state` is rewritten (by rename) on every change;
    mars-core's camera module watches it. `on`, `stream` (the pid of the stream on screen,
    else of one starting), `engine` (what that stream runs on: `intel`, `libcamera`,
    `remote`, `none`), `source` (the chosen device key; empty is the laptop camera),
    `showing` (the key whose picture apps get; empty is the laptop camera or nothing),
    `offers` (offered device keys, comma-separated), `preview`, `switched_off`. The monitor
    reads `source` back when it starts, so the choice outlives a restart of the service
    (not a reboot).
  - The camera key (Fn+F11, `mars-toggle-camera`) is a file,
    `$XDG_RUNTIME_DIR/mars-camera/switched-off`, and a SIGUSR1 to the monitor to look for
    it (it also looks at start). While it's there no stream runs, whoever asks: one running
    is ended at once, and apps still reading get black frames, ten a second, so a call
    carries on with a black picture instead of a frozen one. Being in the runtime
    directory, the switch is back on after a reboot. mars-inbox reads the same file to say
    "camera switched off" in a call and to stop sending its picture.
- `stream.c` → `mars-camera-stream`: the GStreamer pipeline, run only by the monitor (it
  needs the fds below). Intel's `icamerasrc` where
  `/dev/ipu7-psys0` is usable and the plugin loads, `libcamerasrc` otherwise. Noise
  reduction (`denoise.c`, below) works on each frame in place while it is still in ordinary
  memory; then it is copied onto the GPU (`vapostproc`, which also turns it): icamerasrc recycles its
  buffers without regard for a second holder, so its frames can't go to a `tee` directly
  ("unexpected item dequeued", then a data-flow error). From there:
  - the look (`vapostproc name=post`, the Look settings below), then YUY2 1920×1080 to the
    gate, and through it into the loopback device for apps;
  - the preview, `shmsink` at `$XDG_RUNTIME_DIR/mars-camera/preview`: NV12 960×1080, the
    camera alone (top) over the camera with the look (bottom), stacked by `vacompositor`.
    Its two branches stay shut (valves) until a reader connects. The shmsink is
    `async=false`: with its branches shut it never prerolls, and the pipeline would stop
    after one frame.
  - Exposure is metered at the middle of the frame, where a face sits at a laptop
    (`blc-area-mode=on` with an `ae-region`; the HAL uses only the region's centre, and only
    with backlight compensation on). Without it a bright window behind you set the exposure
    and the face went dark.
  - `awb-shift-r/g/b` look like the way to warm the picture but change nothing: the HAL
    scales the AWB result's `accurate_*_per_g`, and the ISP doesn't follow them (measured
    2026-11-19). An assumed colour temperature (`cct_range`) does: 2500 K → R/B 0.85,
    auto 1.33, 5500 K → 2.06 in a warm-lit room. Changing it live takes a second or two to
    settle.
  - The sensor is mounted upside down, and libcamera leaves its flip bits set, which
    reorders the Bayer pattern under the HAL (the picture goes magenta): the stream clears
    them and turns the picture on the GPU instead.
- `mars-camera-stream --remote`: the same pipeline from the look on, fed H.264 by the
  monitor instead of a camera: `appsrc` → `h264parse` → `vah264dec` → `vapostproc name=turn`
  (the device's rotation and Mirror, then letterboxed into 1920×1080 with `add-borders`).
  No noise reduction (the device's own processing runs first). Settings' preview works on it
  as on the camera.

- `intel.sh`: builds Intel's userspace from pinned commits into
  `~/.local/opt/mars-camera` (ipu7-camera-bins, ipu7-camera-hal, icamerasrc). No root.
  The HAL keeps what its 3A learned about the room (`*.aiqd`) in
  `~/.local/state/mars-camera` instead of `/run/camera`, which nothing creates.
  setup.sh runs it detached on IPU7 machines.
- `kernel/`: one DKMS package, `mars-camera`, built by root/apply.sh for kernels matching
  its `BUILD_EXCLUSIVE_KERNEL` (7.3 now).
  - `psys/`: Intel's psys driver from
    [ipu7-drivers](https://github.com/intel/ipu7-drivers) 484d713, built against the 7.3
    staging driver's own headers (copied here; the headers package doesn't ship them).
    Intel's tree has its own copy of those structs, laid out differently, and loading
    that build corrupts memory. `patches/psys-staging-ipu7.patch` drops the two hooks
    the staging driver doesn't have: a lock it keeps itself, and debugfs at the root.
  - `bridge/`: the kernel's ipu-bridge (v7.3.4), plus
    `patches/bridge-940xha-rotation.patch`: the 940XHA reports its sensor upright, so the
    driver is told it's rotated 180°, as the kernel already does for the 960QHA. A
    candidate for upstream; once there, this half goes.
  On a kernel outside the pattern the package doesn't build, the stock modules load, and the
  camera runs on libcamera until the headers here are checked against that kernel and the
  pattern widened.

Also: `root/etc/modules-load.d/mars-camera.conf` and `root/etc/modprobe.d/mars-camera.conf`
(the vision chip that powers the sensor, the loopback device's options),
`root/etc/udev/rules.d/73-mars-camera.rules` (psys for the logged-in user), and
`mars/.config/wireplumber/wireplumber.conf.d/50-mars-camera.conf` (PipeWire offers the
loopback camera only, not libcamera's view of the sensor or the IPU7's raw nodes).

## Sources and the handover

Apps see one camera that never closes, never changes format, and never goes black once it
has shown a picture: sources change behind it.

- The source is the laptop camera or a linked device (mars-link offers its phones and
  tablets over the feed socket, below). The choice is kept even while that device isn't
  offered; meanwhile, the laptop camera stands in.
- One writer at a time. Each stream gets the loopback device as fd 3, but writes to it only
  through its gate: a mutex-guarded flag around the write in the output's `fakesink`
  handoff, so once the gate is shut no frame of that stream reaches apps, not even one in
  flight. A new stream starts shut and says `ready <engine>` on fd 4 for each frame that
  waits at the shut gate. The monitor then shuts the old one's gate (`c` on fd 5, or
  SIGTERM when it should end too) and waits for its `held` (or `shut`, or its exit), then
  opens the new one (`o` on fd 5), which writes the waiting frame at once. Measured in the
  test rig: 6-30 ms from the old letting go to the new one's first frame at the sink, no
  black frames, largest inter-frame gap at the sink under 100 ms across all switches.
- The last frame is kept: a stream whose gate shuts copies the frame it last wrote into a
  memfd (fd 6) and says `held`. While no gate is open (a stream restarting, one that died)
  the monitor rewrites that frame 30 times a second; black only before the first frame of
  a session (when the last app stops, the copy is dropped, so a new call never opens on an
  old picture), and while the camera key has it switched off. While a stream's own input
  stalls (a device's frames stop), the stream rewrites its last frame itself every 50 ms.
- `fps` changes restart the laptop stream through the same path: it shuts its gate (held),
  exits 75, and the next one starts at once; apps see the held frame for the ~1-2 s the
  camera takes to start, not black. (Before, they got black, and a call once dropped.)
- A device source: `want` goes on when an app reads the camera and that device is chosen and
  offered; the remote stream starts gated and the monitor asks for a keyframe, dropping
  units until one comes. If no picture is ready within 3 s, or a live device sends nothing
  for 2 s, the laptop camera takes over through the handover (the remote stream stays,
  shut, waiting); when units come again (keyframe asked for) and decode, the device takes
  back over. Switching from a device to the laptop camera keeps `want` on until the laptop
  camera's first frame has landed, so the device's picture stays live until then.
- The monitor gives the remote stream units over a pipe (fd 7): u32 LE length, then the
  feed's frame payload as is (flags, rotation, capture time, access unit). Its end is
  non-blocking; a unit that doesn't fit is dropped and the next keyframe waited for.

### The feed socket

`$XDG_RUNTIME_DIR/mars-camera/feed`, AF_UNIX stream; the monitor listens, the mars-link
daemon connects (one at a time: a new connection replaces the old). Each message is a u32
LE length (type byte + payload), a type byte, the payload. Daemon → monitor: 1 `offer`
(`key\tname\tlenses`), 2 `gone` (key), 3 `use` (key, empty = the laptop camera),
4 `frame` (u8 flags, bit0 keyframe; u16 LE rotation clockwise to upright; u64 LE capture µs;
one Annex-B access unit). Monitor → daemon: 5 `want` (u8 on/off + key), 6 `keyframe` (key,
at most once a second), 7 `state` (`source\tshowing`, on every change and on connect).
When the daemon goes, its offers go with it. With nobody reading the camera the socket is
just a sleeping fd: measured 0 wakeups and 0 CPU over 10 s with the daemon connected and a
device chosen.

## Picture settings

`~/.config/mars/camera.conf`, `key = value` per line; Settings > Camera writes it (through
mars-core), and a running stream applies changes at once, except `fps`, which restarts the
laptop stream through the handover (apps see the last frame meanwhile).
Missing keys are neutral.

| key | range | neutral | runs on | |
|---|---|---|---|---|
| `fps` | 5–30 | 30 | camera | lower lets each frame expose longer: less grain in dim light (not yet, see the frame rate below) |
| `exposure` | -3–3 | 0 | camera | icamerasrc `ev` (whole steps) |
| `shadows` | -100–100 | 0 | camera | icamerasrc `wdr-level` 0–200 |
| `warmth` | -100–100 | 0 | camera | 0: auto white balance; else `awb-mode=cct_range` around 4000 K + 15 K per step (Settings offers -100 cool, 50 warm, 100 extra warm) |
| `mirror` | 0–1 | 0 | stream | flips left to right (the GPU turn the picture takes anyway), live |
| `saturation` | 0–200 | 100 | look | |
| `contrast` | 50–150 | 100 | look | |
| `brightness` | -50–50 | 0 | look | |
| `skin` | 0–100 | 0 | look | `skin-tone` 3 (off) to 9 |
| `denoise` | 0–100 | 0 | stream | `denoise.c` on the CPU, before the split; 100 is full strength |
| `sharpness` | -100–100 | 0 | look | `sharpen`: 44 is off, 0 softest, 64 sharpest |

"camera" settings are Intel's (they do nothing on the libcamera path) and show on both
halves of Settings' before/after, as does `denoise`; "look" settings run on the GPU and show
only on its right half. Measured (2026-11-19): the look adds no processor time you can
measure.

## Noise reduction

`denoise.c` is a motion-adaptive temporal filter (the algorithm follows [aurora-silicon/camera-denoise](https://github.com/aurora-silicon/camera-denoise)'s
CPU backend, written anew). Each pixel keeps a running mean of up to 8 frames; two motion
tests (the 3x3 sum of |frame − history|, and |5x5 sum of the signed difference|, which
catches a dark thing moving over a dark background) restart it where something moves, so
motion doesn't smear. Where the running mean is young, an edge-clipped 3x3 mean does the
work instead; chroma follows the luma's motion and gets two wider clipped passes, since
low-light colour noise is blotchy. Thresholds follow a noise level measured every frame
(the median |frame − history| over a 16x9 grid of blocks), so it follows the sensor gain.

- The seam down the middle at high gain (columns ~955–964: the frame is read or processed in
  two halves that differ by ~1.7 levels in the dark) is measured from the history every 8th
  frame: per column, the median over rows of the column minus its ±12-column mean. Real
  content varies from row to row and its median is ~0; the seam is the same in every row.
  Offsets under half a level are left alone (else every column gets a little noise), over 6
  are content; at most 4 are taken off. Measured: ±1.7 → mostly ±0.6.
- Specks that remain are the filter's: noise that looks like motion restarts a pixel's mean
  (a lone-pixel clamp on the input changed nothing, so they aren't hot pixels).
- Measured on 60 frames of the dark room at full gain: frame-to-frame luma noise 8.6 → 1.0,
  chroma 4.4 → 1.1. A still scene; motion is the part to judge by eye.
- About 6 ms a 1080p frame on one core, built `-O3 -march=native` (the loops are written so
  GCC vectorizes them: `restrict` rows in helpers, min/max not branches, a float reciprocal
  for 1/(age+1)). Without AVX2 it was ~25 ms.
- Running it on the GPU's copy instead (VA → system memory and back) cost ~7 ms more a frame
  in the download alone: VA's mapped memory is slow for the CPU to read.

## The frame rate the sensor really runs at

icamerasrc delivers ~40.7 fps whatever `fps` asks for (frame durations 24.6 ms, every frame
distinct). The mainline ov02e10 driver writes VBLANK as the frame length to page 1 register
0x35, which the sensor doesn't take (setting vblank to 6000 mid-stream changed nothing);
Intel's out-of-tree driver writes it to the dummy-line register 0x05 instead. Unpatched, `fps`
doesn't slow the sensor, and the longest exposure is ~24 ms: in dim light AE runs out of
exposure and raises gain sooner than it would at 15 fps.

`kernel/patches/sensor-ov02e10-frame-length.patch` writes the frame length as dummy lines
(0x05), as Intel's driver does; the DKMS package installs it. Whether `fps` now slows the sensor
is unmeasured: check frame durations at 15 and 30 (the driver's line-time model is off: 2244
lines take 24.6 ms, not 33.3), then relabel the fps choices or fix pixel_rate.

## Checking it

```
journalctl --user -u mars-camera -f       camera on/off, time to the first frame, each stream's pipeline
ffmpeg -f v4l2 -i /dev/video0 -frames:v 1 x.png
dkms status mars-camera
~/.cache/mars/camera-install.log          intel.sh's last build
```

Hibernate leaves the IPU's firmware unable to boot until a reboot ("FW authentication failed
-110"); after one, the stream fails until then.
