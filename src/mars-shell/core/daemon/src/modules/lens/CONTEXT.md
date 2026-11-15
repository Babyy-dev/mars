# lens

Circle to search (SUPER+A): the system half of `src/mars-lens` (Python), which is the spec.
The ui's `qml/lens` draws the frozen screen and sends the commands below. The topic is not in
INTERFACE.md; this file is its interface.

## The topic `lens` (state)

`{open: false, languages}` while closed. Open: `shot {path, output, width, height}` (logical
size; the picture is a PPM in `<core dir>/lens/`, removed on close), `screen` (`reading`,
`ready`, `failed` + `screenError`), `words` (the whole screen read, logical px, reading order,
each with `up`/`down`/`home`/`end`, the word the keys go to, and `joins`, whether its highlight
continues the word before's), `codes` (QR codes and barcodes on screen, logical boxes),
`selection` (`id`, `kind` area or words, `thumb`, `query`, `reading`, `text`, `empty` (the line
shown with no text: reading, nothing found, or the error), `failed`, `meta`, `codes`),
`translation` (the sheet's: `state` working/done/same/failed, `meta`, `text`), `overlay`
(the screen translated in place: `state` off/waiting/working/shown, `items` with box, `text`,
`ground`, `ink`, `size`). A failed or empty screen translation goes back to off and says why
in the event `lens.note {text}`.

## Commands

Reading ones work in a dev core: `lens.open` (grab, answer `shot`), `lens.close`,
`lens.select {x,y,w,h}`, `lens.pick {first,last}` (screen word indices), `lens.clear`,
`lens.section {x,y}` (answer `{box: [x,y,w,h] | null}`: a tap), `lens.translate {text,
language}`, `lens.translate_screen {language?}` (none: off). Acting ones (refused when
observing): `lens.copy {text}`, `lens.copy_image`, `lens.save`, `lens.search {text}`,
`lens.image_search`, `lens.open_link {url}`. Links open through `spawn.open`, notes through
`notify.post`. Commands are never merged (`latest_key` is none): a select and the copy right
after it must both run, in order.

## Outside facts

- The shot is `grim -o OUTPUT -t ppm -` of Hyprland's focused monitor, asked fresh (the
  `hypr.monitors` topic can trail a focus change). PPM because core and Qt both read it
  without decoding work, and tesseract and zbarimg take it as it is. The logical size is the
  picture's over the monitor's scale, as capture.py does. `MARS_CORE_LENS_PICTURE` (a PPM)
  stands in for the screen in tests, at scale 1 and with no output.
- tesseract: `--psm 3 tsv` on stdin, `OMP_THREAD_LIMIT=1` (its threads made a full screen
  slower, 3.4 s to 2.0 s, ocr.py). The picture is greyed, inverted when its median is dark,
  and doubled with Lanczos when its longer side is under 1600 px; words under confidence 30
  are dropped (noise off icons). The area's OCR starts at once: Python waited for the reveal
  because its own thread held the GIL.
- The resampling copies Pillow's (support stretched when shrinking, normalised taps), the
  grey copies its ITU-R 601 luma, `median` its histogram median, the section finder's edges
  its FIND_EDGES kernel (the border rows kept as they were) and MaxFilter(5) (edges repeated).
  Pillow wasn't installed when this was ported (the Python lens could not start), so there
  are no goldens; the tests pin the behaviour instead.
- zbarimg's XML: data in CDATA, `format='base64'` when it isn't text; boxes are the polygon's
  bounds. The screen is scanned once on open, an area again on select.
- translate-shell (`trans`, Google's free endpoint) prints `[ Source -> Target ]` last, with
  names like `Fran\u{e7}ais`; the line is missing when nothing was translated. The whole
  screen goes as `[1] text [2] text` chunks of up to 1800 characters, three at a time: one
  request per paragraph gets HTTP 429 from Google. Markers come back as `【1】` or `［1］` too.
- Image search: the browser has to upload (the results link only works with the cookie the
  upload sets), so core writes a self-submitting page to `~/.cache/mars-lens/lens-upload.html`
  (the user's cache, also from a dev core) and opens it. The endpoint is unofficial.
- Save goes to `~/$HYPRSHOT_DIR` (default `Pictures/screenshots`), `lens-%Y-%m-%d-%H%M%S.png`.
