# mars-lens

Circle to search for Hyprland. Press **SUPER+A**. The screen freezes. Draw a loop around anything, or drag a box across it. You get:

- the text in it (OCR), which you can edit before using it
- **Copy**, **Translate**, **Search** the web, **Lens** (Google image search), copy the **Image**, **Save** it
- any QR codes or barcodes in it, with Open and Copy

QR codes and barcodes anywhere on screen get a chip with Open and Copy as soon as it opens, before you select anything.

**Text** mode (Tab) highlights every word on screen. Drag across words to select them, like selecting text on a phone. In either mode, a tap on a word picks that word. Once words are picked, dragging on text or on the end handles changes the selection instead of drawing a new circle.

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
| Esc | leave the text box, then clear the selection, then close |

Running `mars-lens` again while it's open closes it.

## Layout

This is code, not config, so it isn't a stow package. `mars/.local/share/mars/bin/mars-lens` is the launcher. It finds this folder through the repo, so nothing here gets symlinked.

```
mars_lens/
  app.py      window, wiring, keys
  canvas.py   frozen screen: gestures, selection, dimming, glow (GSK, GPU-drawn)
  panel.py    result panel + mode pill (CSS matches mars-clipboard)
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
