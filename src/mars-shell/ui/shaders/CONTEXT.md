# shaders

Fragment shaders for `ShaderEffect`s in `qml/design`. QML sets each uniform by name, so the
uniform blocks are the interface: renaming or reordering a member breaks the QML side.

A uniform is never named after a GLSL built-in function (`step`, `mix`, `length`, ...).
SPIRV-Cross renames such a member (`_step`) in the GLSL it writes for the OpenGL backend, while
the reflection keeps the first name, so the backend finds no such uniform and it stays 0 with no
error. `blur.frag` had a `step` until 2026-11-17: both blur passes sampled one texel, and the
overview's backdrop was only the shrunk screen stretched back (text lines showed as streaks).
`qsb --dump` shows the GLSL as the backend gets it.

## What each one copies from GTK / CSS

- `blur.frag`: one direction of a Gaussian, to 3 sigma each side, `texelStep` apart (one texel
  across or down); `BlurredCopy` runs it twice. GSK's blur radius r is sigma r / 2.
- `shadow.frag`: CSS `box-shadow` on a card. Each layer is a Gaussian-blurred rounded rect,
  sigma = blur / 2, computed as erf of the signed distance (Abramowitz-Stegun 7.1.26,
  |error| < 1.5e-7). The shadow is cut out under the card: the glass is translucent and must not
  darken itself. `layer1`/`layer2` are (y offset px, blur px, alpha); `cardOrigin` is where the
  card sits inside the item, in px.
- `glow.frag`: the same erf blur, three coloured layers over each other.
- `round.frag`: GTK's `overflow: hidden` on a rounded box, with a one-pixel soft edge.
- `tint.frag`: a symbolic icon in one colour, as GTK draws one in its label's colour. A QColor
  reaches a ShaderEffect premultiplied, so `tint` is used as is.
- `grey.frag`: CSS `filter: grayscale(1)` (Rec. 709 luminance, alpha kept): a picker tab that
  isn't chosen.
- `pill.frag`: the workspaces' pill. The labels (the source) are drawn white, alpha only; inside
  the pill they take `ink`, the pill itself `fill` (both premultiplied). The labels outside are
  drawn separately in fg, so a label turns colour exactly at the pill's edge, rounded ends
  included, as bar/workspaces.py did by drawing them twice, clipped. `pill` is (x0, y0, x1, y1)
  in the item's px.
- `edgefade.frag`: the marquee's ends fade over `fade` px through an alpha mask, so what is
  behind shows through. The left end fades only once the text has moved (`fadeLeft`).
- `fadeedges.frag`: the same mask along y, both ends (media/widgets.py `FadeEdges`). The top
  `hold` px are hidden before the top fade starts: what a page pins there covers them.
- `seekbar.frag`: media/seek.py's `Seek` snapshot: a capsule line, the played part over the
  track, and a knob with GTK's outset shadow (`knobShadow` is y offset, blur, alpha, as
  `shadow.frag`'s layers). A knob under half a pixel isn't drawn.
- `hills.frag`: media/wave.py `hills()`: a Gaussian hill per band over the played part, drifting
  with `time`, tapered by sin^1.2 toward both ends of it, each band in one of three shades over
  the ones before. The constants are wave.py's `HILLS` and `DRIFT`.
- `wipe.frag`: widgets.py `SungLine` for one word: the text texture is drawn in fg at full
  alpha, and the shader gives it `litAlpha` up to `front` and `unlitAlpha` past it, across a
  linear `edge`; a held word adds a ring-sampled blur of the lit part under it (the glow).
- `coverwash.frag`: art.py `backdrop_images()`: blurred (a full Gaussian to 3 sigma, 25x25 taps on
  mip level 1, sigma `sigma` in uv: PIL's 22 px of 160; a short square kernel on a coarser mip
  left square blotches that the turning copies showed),
  saturation x `saturation` (PIL's ImageEnhance.Color: mixing with Rec. 601 grey), and the
  cover's mean Rec. 709 luminance (the 1x1 mip) capped at `meanCap` on a dark theme, kept above
  1 - `meanCap` on a light one. `soft` adds the radial mask of PIL's `radial_gradient` (0 at the
  centre, 181 mid-edge, 255 in a corner), solid to 60, gone by 181, to the power 1.5.
- `spotlight.frag`: canvas.py's box selection: black outside a rounded hole (even-odd), and
  the aura: a 30 px stroke 4 px outside the hole, blurred 26 (sigma 13, erf of both edges),
  coloured by a conic gradient (0 at the top, clockwise, `spin` degrees on) through red,
  orange, yellow, green, teal, accent_dim, purple and red at 0, .12, .25, .42, .58, .75, .9, 1.
- `cornermarks.frag`: canvas.py's brackets: corners of radius min(16, half a side), arms
  max(r, min(34, side / 2.5)), a 4.5 px line with round ends.
- `wash.frag`: canvas.py's draw_wash: six radial gradients (stops 1, 0.45 at half, 0 at the
  edge) over each other, centres drifting 0.025 of the screen with sin/cos of `time`.
- `recolour.frag`: the wallpaper recolour, the same formula as core's `mars-recolour` (one
  Gaussian weight per palette colour, sigma 42/255 on Rec. 601-weighted distance, the nearest
  colour pulled 0.6 more, 0.55 of the luma kept, mixed at `strength`). The palette is a 17x1
  texture (`paletteStrip`, from `image://palette/...`, src/design/paletteimage.cpp) read at texel centres: legacy GLSL
  ES has no texelFetch. The texel is unpremultiplied before mapping. Pixels left of `from` (uv x)
  are left alone, which is the before/after compare. `radius` rounds the corners in the same pass.
- `flow.frag`: the Settings hero tile: two sine fields mixing bg, accent and green, and a white
  glow orbiting once per `time` cycle of 6 s; every term is periodic in it, so time can run on.
- `glassdigits.frag`: the lock clock's glass (`GlassClock`): `mask` is the digits' stencil,
  `wall` the backdrop's blurred texture and `wallRect` where the clock sits on it. `melt`
  thresholds the stencil's alpha (0.36-0.52) while two digits blur into each other; `solid`
  blends to one flat colour for the start of the flight out of the bar.
- `vignette.frag`: CSS `radial-gradient(120% 95% at 50% 46%, transparent 48%, black 42%)` over
  a top and bottom linear shade, the lock's vignette.
