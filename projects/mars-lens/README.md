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

**QR codes and barcodes** anywhere on screen get a chip with Open and Copy as soon as it opens. The translate button in the bottom pill translates all text on screen.

| key | does |
| --- | --- |
| Tab | switch Circle / Text mode |
| Shift+arrows | extend the word selection (Shift+Home/End: to the line's start/end) |
| arrows | move the word selection |
| Enter | copy the text and close |
| Shift+Enter | copy the translation and close |
| t / s / l / i | translate / search / Lens / copy image |
| Ctrl+S | save the selection to `~/Pictures/screenshots` |
| Ctrl+A | select all text on screen |
| Esc | leave a text field, then clear the selection, then leave text mode, then close |
| typing | (nothing selected) goes into the search pill; Enter searches the web |

Running `mars-lens` again while it's open closes it.

## Layout

This is code, not config, so it isn't a stow package. `mars/.local/share/mars/bin/mars-lens` is the launcher. It finds this folder through the repo, so nothing here gets symlinked.

```
mars_lens/
  app.py      window, wiring, keys
  canvas.py   frozen screen: card, wash, stroke, selection reveal + aura, text selection (GSK, GPU)
  panel.py    top bar, bottom search pill, context pill, results sheet, QR chips
  ocr.py      tesseract TSV -> words with boxes
  actions.py  copy, translate, search, Lens upload, QR, save
  capture.py  grim shot of the focused monitor
  theme.py    colors from ~/.config/mars/theme/colors.css (mars-theme)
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

- **Translate** sends the text to Google Translate, via translate-shell.
- **Search** opens a Google search.
- **Lens** uploads the selected image to Google Lens. It uses an unofficial endpoint (`lens.google.com/v3/upload`), so it may break without warning.

OCR, QR reading and everything else runs locally.
