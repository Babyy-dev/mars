"""Window, wiring and keys."""

import os
import shutil
import statistics
import tempfile
from pathlib import Path

from gi.repository import Gdk, GLib, Gtk
from gi.repository import Gtk4LayerShell as LayerShell

from . import actions, capture, jobs, ocr, theme
from .canvas import REVEAL_S, LensCanvas
from .config import APP_ID, NAMESPACE, OCR_LANGS, TRANSLATE_LANGS, TRANSLATE_TO
from .panel import CSS, CodeChip, ContextPill, SearchPill, Sheet, Toast, TopBar
from .sections import SectionFinder, paragraph_groups, sample_colors

NO_TESSERACT = "OCR needs tesseract:  sudo pacman -S tesseract tesseract-data-eng"
WINDOW_CSS = "window.lens { background: transparent; }\n"
SHEET_W = 860
TOP_LIMIT = 84  # keep selections and pills below the top bar
REVEAL_MS = int(REVEAL_S * 1000) + 20


def rgba(rgb) -> Gdk.RGBA:
    c = Gdk.RGBA()
    c.red, c.green, c.blue, c.alpha = rgb[0] / 255, rgb[1] / 255, rgb[2] / 255, 1.0
    return c


def thumbnail(image, size: int = 96):
    """Center square crop, small: the sheet shows it at 40px (sharp up to 2.4x scale)."""
    side = min(image.size)
    left, top = (image.width - side) // 2, (image.height - side) // 2
    return image.crop((left, top, left + side, top + side)).resize((size, size))


class LensApp(Gtk.Application):
    def __init__(self):
        super().__init__(application_id=APP_ID)
        self.win = None
        self.job = 0                 # bumps on every new selection; stale results are dropped
        self.image = None            # the selection, full resolution
        self.screen_words = None     # None while the whole-screen OCR is still running
        self.waiting_for_words = False
        self.translate_when_read = False  # translate button pressed before the screen was read
        self.tr_job = 0
        self.finder = None
        codes = [code for code, _ in TRANSLATE_LANGS]
        self.lang_i = codes.index(TRANSLATE_TO) if TRANSLATE_TO in codes else 0
        self.chips: list[tuple[CodeChip, tuple]] = []
        self.tmp = Path(tempfile.mkdtemp(prefix="mars-lens-", dir=os.environ.get("XDG_RUNTIME_DIR")))
        self.connect("shutdown", lambda _app: self.cleanup())

    def cleanup(self):
        jobs.kill_all()
        shutil.rmtree(self.tmp, ignore_errors=True)

    # ---- setup ------------------------------------------------------------

    def do_activate(self):
        if self.win:  # launched again while open: close, so one key toggles
            self.quit()
            return
        try:
            self.shot = capture.grab(self.tmp)  # before our window exists, so it's not in the shot
        except Exception as e:  # noqa: BLE001
            actions.notify("mars-lens: screen capture failed", str(e))
            return
        self.build()
        self.start_screen_ocr()
        jobs.background(self._scan_codes)

    def build(self):
        colors_css, colors = theme.load()
        provider = Gtk.CssProvider()
        provider.load_from_string(colors_css + WINDOW_CSS + CSS)
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)

        win = self.win = Gtk.ApplicationWindow(application=self)
        win.add_css_class("lens")
        LayerShell.init_for_window(win)
        LayerShell.set_namespace(win, NAMESPACE)
        LayerShell.set_layer(win, LayerShell.Layer.OVERLAY)
        LayerShell.set_keyboard_mode(win, LayerShell.KeyboardMode.EXCLUSIVE)
        LayerShell.set_exclusive_zone(win, -1)  # cover the bar too: the freeze is the whole output
        for edge in (LayerShell.Edge.TOP, LayerShell.Edge.BOTTOM, LayerShell.Edge.LEFT, LayerShell.Edge.RIGHT):
            LayerShell.set_anchor(win, edge, True)
        monitors = Gdk.Display.get_default().get_monitors()
        for i in range(monitors.get_n_items()):
            if monitors.get_item(i).get_connector() == self.shot.monitor:
                LayerShell.set_monitor(win, monitors.get_item(i))

        texture = Gdk.Texture.new_from_filename(str(self.shot.path))
        self.canvas = LensCanvas(texture, colors, self.on_region, self.on_words, self.on_clear, self.place_overlays,
                                 find_section=self.find_section)
        self.topbar = TopBar(self.quit)
        self.search = SearchPill(self.search_typed, self.text_mode_toggled, self.translate_screen_toggled,
                                 self.cycle_lang)
        self.toast = Toast()
        self.context = ContextPill()
        self.context.set_visible(False)
        self.sheet = Sheet(self.on_action, self.sheet_query)
        self.sheet.set_size_request(min(SHEET_W, self.shot.width - 32), -1)
        self.sheet.set_visible(False)

        overlay = self.overlay = Gtk.Overlay(child=self.canvas)
        for widget in (self.topbar, self.search, self.context, self.sheet, self.toast):
            overlay.add_overlay(widget)
        win.set_child(overlay)
        self.update_lang_labels()

        keys = Gtk.EventControllerKey(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", self.on_key)
        win.add_controller(keys)
        win.present()
        self.canvas.grab_focus()

    # ---- busy: aura spins + sheet progress line ----------------------------

    def busy(self, on: bool):
        self.canvas.set_busy(on)
        self.sheet.set_busy(self.canvas.busy > 0)

    # ---- whole-screen OCR (text mode, tapping words, Select text) ---------

    def start_screen_ocr(self):
        if not ocr.available():
            self.screen_words = []
            self.search.text_btn.set_tooltip_text(NO_TESSERACT)
            return
        jobs.background(self._screen_ocr)

    def _screen_ocr(self):
        try:
            words = [w.moved(0, 0, self.shot.scale) for w in ocr.read(self.shot.image)]
        except Exception as e:  # noqa: BLE001
            words = []
            GLib.idle_add(self.search.text_btn.set_tooltip_text, f"OCR failed: {e}")
        GLib.idle_add(self.screen_ocr_done, words)

    def screen_ocr_done(self, words):
        self.screen_words = words
        self.canvas.set_words(words)
        if self.waiting_for_words:
            self.waiting_for_words = False
            self.busy(False)
        if self.translate_when_read:
            self.translate_when_read = False
            self.busy(False)
            self.start_screen_translation()
        self.update_context()

    def set_mode(self, mode: str):
        if mode == self.canvas.mode:
            return
        self.canvas.set_mode(mode)
        self.search.text_btn.set_active(mode == "text")
        if mode == "text" and self.screen_words is None and not self.waiting_for_words:
            self.waiting_for_words = True
            self.busy(True)

    def text_mode_toggled(self, active: bool):
        self.set_mode("text" if active else "circle")

    # ---- tap a section -----------------------------------------------------

    def find_section(self, x, y):
        if self.finder is None:
            self.finder = SectionFinder(self.shot.image, self.shot.width, self.shot.height)
        return self.finder.find(x, y, self.screen_words or [])

    # ---- translation: target language, and the whole screen in place ------

    @property
    def lang(self) -> tuple[str, str]:
        return TRANSLATE_LANGS[self.lang_i]

    def update_lang_labels(self):
        code, name = self.lang
        self.search.lang_btn.get_child().set_label(code.upper())
        self.search.lang_btn.set_tooltip_text(f"Translate into {name} (click: next, right-click: previous, ⇧T)")
        self.sheet.tr_lang.get_child().set_label(f"→ {name}")

    def cycle_lang(self, step: int):
        self.lang_i = (self.lang_i + step) % len(TRANSLATE_LANGS)
        self.update_lang_labels()
        self.toast.show(f"Translate into {self.lang[1]}", 1400)
        if self.search.tr_btn.get_active():
            self.start_screen_translation()
        if self.sheet.get_visible() and self.sheet.tr_section.get_visible():
            self.on_action("translate")

    def translate_screen_toggled(self, active: bool):
        if not active:
            self.tr_job += 1
            if self.translate_when_read:
                self.translate_when_read = False
                self.busy(False)
            self.canvas.set_translations([])
            return
        if self.screen_words is None:  # still reading the screen: translate when it's done
            self.translate_when_read = True
            self.busy(True)
            return
        self.start_screen_translation()

    def start_screen_translation(self):
        self.tr_job += 1
        self.busy(True)
        jobs.background(self._translate_screen, self.tr_job, self.lang[0])

    def _translate_screen(self, job, lang):
        groups = [(box, " ".join(w.text for w in ws), ws) for box, ws in paragraph_groups(self.screen_words)]
        groups = [g for g in groups if sum(ch.isalpha() for ch in g[1]) >= 2]
        texts = [text for _, text, _ in groups]
        outs, err = [None] * len(texts), None
        if texts:
            try:
                outs = actions.translate_many(texts, lang)
            except Exception as e:  # noqa: BLE001
                err = str(e)
        s = self.shot.scale
        items = []
        for (box, text, ws), out in zip(groups, outs):
            if not out or actions.same_text(out, text):
                continue  # already in that language: leave the original showing
            x0, y0, x1, y1 = box
            bg, fg = sample_colors(self.shot.image, (x0 * s, y0 * s, x1 * s, y1 * s))
            font_px = statistics.median(w.h for w in ws)
            items.append((x0, y0, x1 - x0, y1 - y0, out, rgba(bg), rgba(fg), font_px))
        GLib.idle_add(self.screen_translated, job, items, err)

    def screen_translated(self, job, items, err):
        self.busy(False)
        if job != self.tr_job:
            return
        if err or not items:
            self.toast.show(f"Translation failed: {err}" if err else
                            f"Nothing to translate: the text is already in {self.lang[1]}. "
                            f"Pick another language with the {self.lang[0].upper()} button or ⇧T.", 4000)
            self.search.tr_btn.set_active(False)
            return
        self.canvas.set_translations(items)

    # ---- QR codes / barcodes anywhere on screen: a chip under each ---------

    def _scan_codes(self):
        try:
            codes = actions.find_codes(self.shot.image)
        except Exception:  # noqa: BLE001
            codes = []
        GLib.idle_add(self.codes_found, codes)

    def codes_found(self, codes):
        s = self.shot.scale
        boxes = []
        for text, (x0, y0, x1, y1) in codes:
            box = (x0 / s, y0 / s, (x1 - x0) / s, (y1 - y0) / s)
            boxes.append(box)
            chip = CodeChip(text, self.on_action)
            chip.set_visible(not self.sheet.get_visible())
            self.overlay.add_overlay(chip)
            self.chips.append((chip, box))
        self.canvas.set_code_boxes(boxes)
        self.place_overlays()

    def show_chips(self, show: bool):
        for chip, _box in self.chips:
            chip.set_visible(show)

    # ---- layout that follows the canvas (card scale, pan, selection) ------

    def selection_box(self):
        return self.canvas.sel_shown if self.canvas.sel else self.canvas.picked_box()

    def place_overlays(self):
        w, h = self.canvas.get_width() or self.shot.width, self.canvas.get_height() or self.shot.height
        for chip, box in self.chips:
            chip.place(self.canvas.to_view_box(box), w, h)
        box = self.selection_box()
        if box and self.context.get_visible():
            self.context.place(self.canvas.to_view_box(box), w, TOP_LIMIT)

    def update_context(self):
        """Box: "Select text" (if there's text in it). Words: Copy / Translate / Search."""
        if self.canvas.picked:
            self.context.set_buttons([("Copy", lambda: self.on_action("copy")),
                                      ("Translate", lambda: self.on_action("translate")),
                                      ("Search", lambda: self.on_action("search"))])
            self.context.set_visible(True)
        elif self.canvas.sel and self.canvas.words_in(self.canvas.sel):
            self.context.set_buttons([("Select text", self.canvas.select_text_in_box)])
            self.context.set_visible(True)
        else:
            self.context.set_visible(False)
        self.place_overlays()

    def update_pan(self):
        """Slide the card up if the sheet would cover the selection."""
        box = self.canvas.sel or self.canvas.picked_box()
        if not self.sheet.get_visible() or not box:
            self.canvas.set_pan(0)
            return False
        sheet_h = self.sheet.measure(Gtk.Orientation.VERTICAL, SHEET_W)[1]
        sheet_top = self.canvas.get_height() - sheet_h
        _x0, y0, _x1, y1 = self.canvas.to_view_box(box)
        y0, y1 = y0 - self.canvas.pan, y1 - self.canvas.pan  # as if unpanned
        pan = min(0, sheet_top - 28 - y1)
        pan = max(pan, TOP_LIMIT + 50 - y0)  # never push the top of it under the top bar
        self.canvas.set_pan(min(0, pan))
        return False

    # ---- selections -------------------------------------------------------

    def show_sheet(self, query: str, placeholder: str):
        thumb = Gdk.Texture.new_from_bytes(GLib.Bytes.new(actions.png_bytes(thumbnail(self.image))))
        self.sheet.reset(thumb, query, placeholder)
        self.sheet.set_visible(True)
        self.search.set_visible(False)
        self.show_chips(False)
        GLib.idle_add(self.update_pan)

    def on_region(self, x, y, w, h):
        self.job += 1
        self.image = self.shot.crop(x, y, w, h)
        self.show_sheet("", "Search this image, or type a question")
        self.update_context()
        self.busy(True)
        # Start OCR once the grow-out animation is done: preparing the image holds the GIL
        # long enough to drop frames mid-animation.
        GLib.timeout_add(REVEAL_MS, lambda job=self.job, image=self.image:
                         jobs.background(self._read_region, job, image) and False)

    def _read_region(self, job, image):
        words, codes, err = [], [], None
        if not ocr.available():
            err = NO_TESSERACT
        else:
            try:
                words = ocr.read(image)
            except Exception as e:  # noqa: BLE001
                err = f"OCR failed: {e}"
        try:
            codes = actions.read_codes(image)
        except Exception:  # noqa: BLE001
            pass
        GLib.idle_add(self.region_done, job, words, codes, err)

    def region_done(self, job, words, codes, err):
        self.busy(False)
        if job != self.job:
            return
        if err:
            self.sheet.set_error(err)
        else:
            self.sheet.set_text(ocr.text_of(words))
        self.sheet.set_codes(codes)
        found = f"{len(words)} words · " if words else ""
        self.sheet.meta.set_label(f"{found}{self.image.width}×{self.image.height} · {OCR_LANGS}")
        GLib.idle_add(self.update_pan)

    def on_words(self, words):
        if not words:
            return
        self.job += 1
        pad = 6
        x0, y0 = max(min(w.x for w in words) - pad, 0), max(min(w.y for w in words) - pad, 0)
        x1 = min(max(w.x + w.w for w in words) + pad, self.shot.width)
        y1 = min(max(w.y + w.h for w in words) + pad, self.shot.height)
        self.image = self.shot.crop(x0, y0, x1 - x0, y1 - y0)
        text = ocr.text_of(words)
        self.show_sheet(" ".join(text.split())[:300], "")
        self.sheet.set_text(text)
        self.sheet.meta.set_label(f"{len(words)} word{'s' if len(words) != 1 else ''}")
        self.update_context()

    def on_clear(self):
        self.job += 1
        self.image = None
        self.sheet.set_visible(False)
        self.context.set_visible(False)
        self.search.set_visible(True)
        self.show_chips(True)
        self.canvas.set_pan(0)

    def clear(self):
        self.canvas.clear()
        self.on_clear()

    # ---- actions ----------------------------------------------------------

    def search_typed(self, text: str):
        """Typed into the bottom pill with nothing selected: a plain web search."""
        if text:
            actions.web_search(text)
            self.quit()

    def sheet_query(self, text: str):
        """Enter in the sheet's field: search what's typed there, or the image if it's empty."""
        if text:
            actions.web_search(text)
            self.quit()
        else:
            self.on_action("lens")

    def on_action(self, name: str):
        verb, _, arg = name.partition(":")
        if verb == "open" and arg:  # a QR code's link
            actions.open_url(arg)
            self.quit()
            return
        if verb == "copy" and arg:  # a QR code's content
            actions.copy_text(arg)
            self.quit()
            return
        if self.image is None:
            return
        text = self.sheet.text()
        if name == "copy" and text:
            actions.copy_text(text)
            self.quit()
        elif name == "copy-translation" and self.sheet.translation:
            actions.copy_text(self.sheet.translation)
            self.quit()
        elif name == "search":
            query = self.sheet.query.get_text().strip() or text
            if query:
                actions.web_search(query)
                self.quit()
            else:
                self.on_action("lens")
        elif name == "image":
            actions.copy_image(self.image)
            self.quit()
        elif name == "save":
            path = actions.save(self.image)
            actions.notify("Saved selection", str(path).replace(str(Path.home()), "~", 1))
            self.quit()
        elif name in ("lang+", "lang-"):
            self.cycle_lang(1 if name == "lang+" else -1)
        elif name == "translate" and text:
            self.sheet.set_translation("translating…")
            self.busy(True)
            jobs.background(self._translate, self.job, text, self.lang[0])
            GLib.idle_add(self.update_pan)
        elif name == "lens":
            self.sheet.meta.set_label("uploading to Google Lens…")
            self.busy(True)
            jobs.background(self._lens, self.job, self.image)

    def _translate(self, job, text, lang):
        try:
            result, err = actions.translate(text, lang), None
        except Exception as e:  # noqa: BLE001
            result, err = None, str(e)
        GLib.idle_add(self.translate_done, job, text, result, err)

    def translate_done(self, job, text, result, err):
        self.busy(False)
        if job != self.job:
            return
        name = self.lang[1]
        if err:
            self.sheet.set_translation("translation failed", err, error=True)
        elif result.same_language or actions.same_text(result.text, text):
            self.sheet.set_translation(f"already in {name}",
                                       f"This is already in {name}. Pick another language with the "
                                       f"→ {name} button or ⇧T.", hint=True)
        else:
            self.sheet.set_translation(f"{result.source} → {result.target}", result.text)
        GLib.idle_add(self.update_pan)

    def _lens(self, job, image):
        try:
            url, err = actions.lens_url(image), None
        except Exception as e:  # noqa: BLE001
            url, err = None, str(e)
        GLib.idle_add(self.lens_done, job, url, err)

    def lens_done(self, job, url, err):
        self.busy(False)
        if url:
            actions.open_url(url)
            self.quit()
        elif job == self.job:
            self.sheet.meta.set_label(err)

    # ---- keys -------------------------------------------------------------

    def type_into(self, entry: Gtk.Entry, char: str):
        entry.grab_focus()
        entry.set_text(entry.get_text() + char)
        entry.set_position(-1)

    def on_key(self, _ctl, keyval, _code, state):
        ctrl = bool(state & Gdk.ModifierType.CONTROL_MASK)
        shift = bool(state & Gdk.ModifierType.SHIFT_MASK)
        sheet_up = self.sheet.get_visible()
        editing = self.sheet.editing() or self.search.entry.get_delegate().has_focus()

        if keyval == Gdk.KEY_Escape:
            if editing:
                self.canvas.grab_focus()
            elif sheet_up:
                self.clear()
            elif self.search.tr_btn.get_active():
                self.search.tr_btn.set_active(False)
            elif self.canvas.mode == "text":
                self.set_mode("circle")
            else:
                self.quit()
            return True
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and sheet_up and (ctrl or not editing):
            self.on_action("copy-translation" if shift and self.sheet.translation else "copy")
            return True
        if ctrl and keyval == Gdk.KEY_s and sheet_up:
            self.on_action("save")
            return True
        if ctrl and keyval == Gdk.KEY_a and not editing:
            self.set_mode("text")
            self.canvas.select_all_words()
            return True
        if editing:
            return False  # typing a query / fixing OCR text: letters are not shortcuts here
        if keyval in (Gdk.KEY_Tab, Gdk.KEY_ISO_Left_Tab):
            self.set_mode("circle" if self.canvas.mode == "text" else "text")
            return True
        arrows = {Gdk.KEY_Left: "left", Gdk.KEY_Right: "right", Gdk.KEY_Up: "up", Gdk.KEY_Down: "down",
                  Gdk.KEY_Home: "home", Gdk.KEY_End: "end"}
        if keyval in arrows and (self.canvas.picked or self.canvas.mode == "text"):
            if self.canvas.move(arrows[keyval], extend=shift):
                return True
        if ctrl and keyval == Gdk.KEY_c and sheet_up:
            self.on_action("copy")
            return True
        if keyval == Gdk.KEY_T and not ctrl:
            self.cycle_lang(1)
            return True
        shortcuts = {Gdk.KEY_t: "translate", Gdk.KEY_s: "search", Gdk.KEY_l: "lens", Gdk.KEY_i: "image"}
        if sheet_up and not ctrl and keyval in shortcuts:
            self.on_action(shortcuts[keyval])
            return True
        char = chr(Gdk.keyval_to_unicode(keyval)) if Gdk.keyval_to_unicode(keyval) > 31 else ""
        if char and not ctrl and not sheet_up:  # start typing anywhere: it goes into the search pill
            self.type_into(self.search.entry, char)
            return True
        return False


def main() -> int:
    return LensApp().run(None)
