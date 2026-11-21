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
  (an app started or stopped streaming). On a start it runs `mars-camera-stream` with the
  device as fd 3 and writes black frames until the stream says its first frame is through
  (fd 4, with the source it runs on); 1.5 s after the last user stops it ends the stream. A
  stream that fails is started again after 2 s while someone still wants it; one that was
  ending when a user came back starts again at once.
  - Settings' preview is a user too: it holds a connection to the unix socket
    `$XDG_RUNTIME_DIR/mars-camera/want` while it shows. Nothing is sent either way.
  - `$XDG_RUNTIME_DIR/mars-camera/state` (`on`, `stream` pid, `source`, `preview`,
    `switched_off`) is rewritten (by rename) on every change; mars-core's camera module
    watches it.
  - The camera key (Fn+F11, `mars-toggle-camera`) is a file,
    `$XDG_RUNTIME_DIR/mars-camera/switched-off`, and a SIGUSR1 to the monitor to look for
    it (it also looks at start). While it's there no stream runs, whoever asks: one running
    is ended at once, and apps still reading get black frames, ten a second, so a call
    carries on with a black picture instead of a frozen one. Being in the runtime
    directory, the switch is back on after a reboot. mars-inbox reads the same file to say
    "camera switched off" in a call and to stop sending its picture.
- `stream.c` → `mars-camera-stream`: the GStreamer pipeline. Intel's `icamerasrc` where
  `/dev/ipu7-psys0` is usable and the plugin loads, `libcamerasrc` otherwise. Noise
  reduction (`denoise.c`, below) works on each frame in place while it is still in ordinary
  memory; then it is copied onto the GPU (`vapostproc`, which also turns it): icamerasrc recycles its
  buffers without regard for a second holder, so its frames can't go to a `tee` directly
  ("unexpected item dequeued", then a data-flow error). From there:
  - the look (`vapostproc name=post`, the Look settings below), then YUY2 1920×1080 into
    the loopback device for apps;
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

## Picture settings

`~/.config/mars/camera.conf`, `key = value` per line; Settings > Camera writes it (through
mars-core), and a running stream applies changes at once, except `fps`, which restarts it.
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
Intel's out-of-tree driver writes it to the dummy-line register 0x05 instead. So `fps` doesn't
slow the sensor yet, and the longest exposure is ~24 ms: in dim light AE runs out of exposure
and raises gain sooner than it would at 15 fps.

## Checking it

```
journalctl --user -u mars-camera -f       camera on/off, time to the first frame, each stream's pipeline
ffmpeg -f v4l2 -i /dev/video0 -frames:v 1 x.png
dkms status mars-camera
~/.cache/mars/camera-install.log          intel.sh's last build
```

Hibernate leaves the IPU's firmware unable to boot until a reboot ("FW authentication failed
-110"); after one, the stream fails until then.
