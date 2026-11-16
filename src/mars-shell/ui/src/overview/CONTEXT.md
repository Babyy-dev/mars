# src/overview: live window pictures

The workspace overview's pictures: src/mars-overview's capture helper (C) and gpu.py, moved
into the ui. Windows are captured with ext-image-copy-capture on ext-foreign-toplevel-list
handles (the identifier is Hyprland's stableId), the screen once with the output source, into
GBM dmabufs that the scene graph shows through EGLImages. No pixels pass through the CPU.

## Threads

- `CaptureClient` is its own Wayland connection on a thread of its own (`LiveCapture` makes one
  per open and lets it go on close): its roundtrips and buffer work never hold the gui thread.
  Buffers, frames and gone windows come back as queued signals; releases go to it the same way.
- `LiveCapture` (gui thread) keeps per window the buffers, the frame held for the next tick and
  the frame shown. `LivePicture::updatePaintNode` (render thread, gui blocked in the sync) asks
  it for the shown buffer's texture and counts its use, so a buffer goes back to the compositor
  only once no picture draws it any more: the render loop has swapped every frame that read it
  by then (sync, render, swap run in turn on the render thread). GTK's texture destroy callback
  did the same in gpu.py.
- Textures (EGLImage + GL texture) live in `DmabufTextures`, render thread only, cleared by a
  render job on close or when the window's scene graph goes. Only the OpenGL backend is handled
  (the ui's default).
- Buffer ids are unique for the process, so a late signal of a closed overview can't touch the
  next one's buffers.

## One clock (the Hyprland 0.57 deadlock fix, kept)

Hyprland fills a capture only when it redraws the screen, and then fills every capture
waiting. With nothing else moving the cards froze. So `LiveCapture` ticks `tickRate` times a
second: each tick shows the frames that came since the last one and bumps `beat`, which a
`FramePulse` pixel in the corner draws (two nearly transparent blacks), so the overview
commits and Hyprland redraws once per tick. A window asks for its next frame only when due:
`(ticks - 0.4) / tickRate` after its last one was ready, ticks being the tick rate over its own
rate (30 for the current workspace, 10 for the others), so the redraw of the tick it is due at
fills it and no earlier one. Three buffers per window: one shown, one held, one being filled.
Measured in the Python (2026-11-13): Hyprland 8-9% of a core, 30/10 fps exactly.

## Decided

- Every window's capture starts when the overview opens, the others' too (the Python started
  those after the opening zoom and showed last time's JPEGs meanwhile; that needed Pillow).
  Not measured here yet against the zoom's smoothness.
- Shrinking: `picture.frag` averages up to 4x4 taps over a pixel's footprint when a picture is
  drawn at under 1/1.5 of its size (GTK used mipmaps below half size; a live buffer has none).
- No grim fallback: a window that can't be captured stays a plain card with its class.
