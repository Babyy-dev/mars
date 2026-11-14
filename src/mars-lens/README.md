# mars-lens

Circle to search for Hyprland, modeled on the phone version. Its timing and layout were matched against a frame-by-frame recording of circle to search on a Galaxy.

Press **SUPER+A**:
- The screen freezes into a rounded card, and a soft color wash (your palette's aurora colors) drifts over it.
- **Draw a loop** around anything, or drag a box across it. The selection grows out of the loop and glows, the rest goes dark, and a results sheet slides up.
- **Type** to search the web right away.

The results sheet has:
- a thumbnail of the selection and a query field (Enter searches what you type, or runs Lens if it's empty)
- **Lens** (Google image search), **Search**, **Copy text**, **Translate**, **Copy image**, **Save**
- the text found in the selection (OCR), which you can edit, plus the translation once you ask for one, and any QR codes

**Select text:** the pill above a box selection picks the words inside it. Or tap a word, or press Tab and drag across text. You get a phone-style text selection: drag the teardrop handles or use Shift+arrows, and use Copy / Translate / Search in the pill above it. Once words are selected, dragging on text changes the selection instead of drawing a new circle.

**Tap** to select, like the phone:
- a word picks that word
- a paragraph, card or image selects that section
- empty background clears the selection

**Translate** (󰗊 in the bottom pill) rewrites the screen's text in place, in each paragraph's own colors. The button next to it (EN) picks the target language: click for the next, right-click for the previous, or press ⇧T. If the text is already in that language, mars-lens says so instead of showing the same text. The languages are listed in `config.py`.

**QR codes and barcodes** anywhere on screen get a chip with Open and Copy as soon as it opens.

| key | does |
| --- | --- |
| Tab | switch Circle / Text mode |
| Shift+arrows | extend the word selection (Shift+Home/End: to the line's start/end) |
| arrows | move the word selection |
| Enter | copy the text and close |
| Shift+Enter | copy the translation and close |
| t / s / l / i | translate / search / Lens / copy image |
| ⇧T | next translation language |
| Ctrl+S | save the selection to `~/Pictures/screenshots` |
| Ctrl+A | select all text on screen |
| Esc | leave a text field, then clear the selection, then turn off in-place translation, then leave text mode, then close |
| typing | (nothing selected) goes into the search pill; Enter searches the web |

Running `mars-lens` again while it's open closes it.

## Layout

This is code, not config, so it isn't a stow package. `mars/.local/share/mars/bin/mars-lens` is the launcher. It finds this folder through the repo, so nothing here gets symlinked.

It runs as its own process (not inside mars-shell: it's used rarely and holds a full-screen capture while open), but its widgets use mars-shell's design system: the shared theme, tokens, `Presence` springs and `Spinner` from `../mars-legacy/mars_shell/shared`, imported directly (`__main__.py` puts `../mars-shell` on the path). `panel.py`'s CSS holds only what is lens's own.

```
mars_lens/
  app.py      window, wiring, keys
  canvas.py   frozen screen: card, wash, stroke, selection reveal + aura, text selection (GSK, GPU)
  panel.py    top bar, bottom search pill, context pill, results sheet, QR chips, toast
  sections.py tap targets: visual paragraphs, cards, images; paragraph colors for in-place translation
  ocr.py      tesseract TSV -> words with boxes
  actions.py  copy, translate, search, Lens upload, QR, save
  capture.py  grim shot of the focused monitor
  theme.py    the palette as RGBA for the canvas (widgets use mars-shell's theme)
  config.py   languages, search URL, save folder
```

## Dependencies

```
sudo pacman -S tesseract tesseract-data-eng translate-shell
```

These were already installed: python-gobject, gtk4-layer-shell, python-pillow, grim, wl-clipboard, zbar, curl.

For more OCR languages, install for example `tesseract-data-hin` and set `OCR_LANGS = "eng+hin"` in `config.py`.

## What leaves your machine

Only what you ask for:

- **Translate** sends the text to Google Translate through translate-shell (`trans`), which uses Google's free web endpoint, so no API key. A whole-screen translation packs all paragraphs into a few requests: one request per paragraph gets you rate-limited by Google (HTTP 429). Japanese and Chinese need a CJK font (`noto-fonts-cjk`) to show up in place.
- **Search** opens a Google search.
- **Lens** opens the selection in Google Lens. The browser does the upload (mars-lens writes a self-submitting page to `~/.cache/mars-lens/` and opens it), because the results link only works with the cookie Google sets on that upload. It uses an unofficial endpoint (`lens.google.com/v3/upload`), so it may break without warning.

OCR, QR reading and everything else runs locally.
