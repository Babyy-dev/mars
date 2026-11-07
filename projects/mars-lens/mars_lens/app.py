"""Window, wiring and keys."""

import os
import shutil
import tempfile
from pathlib import Path

from gi.repository import Gdk, GLib, Gtk
from gi.repository import Gtk4LayerShell as LayerShell

from . import actions, capture, jobs, ocr, theme
from .canvas import LensCanvas
from .config import APP_ID, NAMESPACE, OCR_LANGS, TRANSLATE_TO
from .panel import CSS, ICON_CIRCLE, ICON_TEXT, CodeChip, ModeBar, Panel

NO_TESSERACT = "OCR needs tesseract:  sudo pacman -S tesseract tesseract-data-eng"
WINDOW_CSS = "window.lens { background: transparent; }\n"


class LensApp(Gtk.Application):
    def __init__(self):
        super().__init__(application_id=APP_ID)
        self.win = None
        self.job = 0                 # bumps on every new selection; stale results are dropped
        self.image = None            # the selection, full resolution
        self.screen_words = None     # None while the whole-screen OCR is still running
        self.waiting_for_words = False
        self.chips: list[CodeChip] = []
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
        self.canvas = LensCanvas(texture, colors, self.on_region, self.on_words, self.on_clear)
        self.modebar = ModeBar(self.set_mode)
        self.panel = Panel(self.on_action)
        self.panel.set_halign(Gtk.Align.CENTER)
        self.panel.set_visible(False)

        overlay = self.overlay = Gtk.Overlay(child=self.canvas)
        overlay.add_overlay(self.modebar)
        overlay.add_overlay(self.panel)
        win.set_child(overlay)

        keys = Gtk.EventControllerKey(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", self.on_key)
        win.add_controller(keys)
        win.present()
        self.canvas.grab_focus()

    # ---- whole-screen OCR (for text mode and tapping words) ---------------

    def start_screen_ocr(self):
        if not ocr.available():
            self.screen_words = []
            self.modebar.set_text_status(NO_TESSERACT)
            return
        jobs.background(self._screen_ocr)

    def _screen_ocr(self):
        try:
            words = [w.moved(0, 0, self.shot.scale) for w in ocr.read(self.shot.image)]
        except Exception as e:  # noqa: BLE001
            words = []
            GLib.idle_add(self.modebar.set_text_status, f"OCR failed: {e}")
        GLib.idle_add(self.screen_ocr_done, words)

    def screen_ocr_done(self, words):
        self.screen_words = words
        self.canvas.set_words(words)
        if self.waiting_for_words:
            self.waiting_for_words = False
            self.canvas.set_busy(False)

    # ---- QR codes / barcodes anywhere on screen: pin a chip under each ----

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
            box = (x0 / s, y0 / s, x1 / s, y1 / s)
            boxes.append((box[0], box[1], box[2] - box[0], box[3] - box[1]))
            chip = CodeChip(text, self.on_action)
            chip.place(box, self.shot.width, self.shot.height)
            chip.set_visible(not self.panel.get_visible())
            self.overlay.add_overlay(chip)
            self.chips.append(chip)
        self.canvas.set_code_boxes(boxes)

    def show_chips(self, show: bool):
        for chip in self.chips:
            chip.set_visible(show)

    def set_mode(self, mode: str):
        if mode == self.canvas.mode:
            return
        self.canvas.set_mode(mode)
        self.modebar.set_mode(mode)
        if mode == "text" and self.screen_words is None and not self.waiting_for_words:
            self.waiting_for_words = True
            self.canvas.set_busy(True)  # edge glow until the words show up

    # ---- selections -------------------------------------------------------

    def show_panel(self, icon: str, title: str, meta: str, box: tuple[float, float, float, float]):
        """box: the selection as (x0, y0, x1, y1). The panel goes on the other half of the
        screen, and stays where it is while the selection changes unless it would cover it."""
        self.panel.reset(icon, title, meta)
        self.show_chips(False)
        if self.panel.get_visible() and not self.panel_covers(box):
            return
        if (box[1] + box[3]) / 2 > self.canvas.get_height() / 2:
            self.panel.set_valign(Gtk.Align.START)
            self.panel.set_margin_top(84)
            self.panel.set_margin_bottom(0)
        else:
            self.panel.set_valign(Gtk.Align.END)
            self.panel.set_margin_top(0)
            self.panel.set_margin_bottom(40)
        self.panel.set_visible(True)

    def panel_covers(self, box) -> bool:
        ok, b = self.panel.compute_bounds(self.canvas)
        if not ok:
            return True
        x, y, w, h = b.get_x(), b.get_y(), b.get_width(), b.get_height()
        return box[0] < x + w and box[2] > x and box[1] < y + h and box[3] > y

    def on_region(self, x, y, w, h):
        self.job += 1
        self.image = self.shot.crop(x, y, w, h)
        self.show_panel(ICON_CIRCLE, "Selection", f"{self.image.width}×{self.image.height}", (x, y, x + w, y + h))
        self.canvas.set_busy(True)
        jobs.background(self._read_region, self.job, self.image, x, y)

    def _read_region(self, job, image, x, y):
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
        GLib.idle_add(self.region_done, job, words, codes, err, x, y)

    def region_done(self, job, words, codes, err, x, y):
        self.canvas.set_busy(False)
        if job != self.job:
            return
        s = self.shot.scale
        self.canvas.set_region_words([w.moved(x * s, y * s, s) for w in words])
        if err:
            self.panel.set_error(err)
        else:
            self.panel.set_text(ocr.text_of(words))
        self.panel.set_codes(codes)
        found = f"{len(words)} words · " if words else ""
        self.panel.meta.set_label(f"{found}{self.image.width}×{self.image.height} · {OCR_LANGS}")

    def on_words(self, words):
        if not words:
            return
        self.job += 1
        pad = 6
        x0, y0 = min(w.x for w in words) - pad, min(w.y for w in words) - pad
        x1, y1 = max(w.x + w.w for w in words) + pad, max(w.y + w.h for w in words) + pad
        x0, y0 = max(x0, 0), max(y0, 0)
        x1, y1 = min(x1, self.shot.width), min(y1, self.shot.height)
        self.image = self.shot.crop(x0, y0, x1 - x0, y1 - y0)
        count = f"{len(words)} word{'s' if len(words) != 1 else ''}"
        self.show_panel(ICON_TEXT, "Text", count, (x0, y0, x1, y1))
        self.panel.set_text(ocr.text_of(words))

    def on_clear(self):
        self.job += 1
        self.image = None
        self.panel.set_visible(False)
        self.show_chips(True)

    # ---- actions ----------------------------------------------------------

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
        text = self.panel.text()
        if name == "copy" and text:
            actions.copy_text(text)
            self.quit()
        elif name == "copy-translation" and self.panel.translation:
            actions.copy_text(self.panel.translation)
            self.quit()
        elif name == "search" and text:
            actions.web_search(text)
            self.quit()
        elif name == "image":
            actions.copy_image(self.image)
            self.quit()
        elif name == "save":
            path = actions.save(self.image)
            actions.notify("Saved selection", str(path).replace(str(Path.home()), "~", 1))
            self.quit()
        elif name == "translate" and text:
            self.panel.set_translation(f"auto → {TRANSLATE_TO} · translating…")
            self.canvas.set_busy(True)
            jobs.background(self._translate, self.job, text)
        elif name == "lens":
            self.panel.meta.set_label("uploading to Google Lens…")
            self.canvas.set_busy(True)
            jobs.background(self._lens, self.job, self.image)

    def _translate(self, job, text):
        try:
            result, err = actions.translate(text), False
        except Exception as e:  # noqa: BLE001
            result, err = str(e), True
        GLib.idle_add(self.translate_done, job, result, err)

    def translate_done(self, job, result, err):
        self.canvas.set_busy(False)
        if job == self.job:
            self.panel.set_translation(f"auto → {TRANSLATE_TO}", result, error=err)

    def _lens(self, job, image):
        try:
            url, err = actions.lens_url(image), None
        except Exception as e:  # noqa: BLE001
            url, err = None, str(e)
        GLib.idle_add(self.lens_done, job, url, err)

    def lens_done(self, job, url, err):
        self.canvas.set_busy(False)
        if url:
            actions.open_url(url)
            self.quit()
        elif job == self.job:
            self.panel.meta.set_label(err)

    # ---- keys -------------------------------------------------------------

    def on_key(self, _ctl, keyval, _code, state):
        ctrl = bool(state & Gdk.ModifierType.CONTROL_MASK)
        shift = bool(state & Gdk.ModifierType.SHIFT_MASK)
        editing = self.panel.view.has_focus()
        panel_up = self.panel.get_visible()

        if keyval == Gdk.KEY_Escape:
            if editing:
                self.canvas.grab_focus()
            elif panel_up:
                self.canvas.clear()
                self.on_clear()
            else:
                self.quit()
            return True
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and panel_up and (ctrl or not editing):
            self.on_action("copy-translation" if shift and self.panel.translation else "copy")
            return True
        if ctrl and keyval == Gdk.KEY_s and panel_up:
            self.on_action("save")
            return True
        if ctrl and keyval == Gdk.KEY_a and not editing:
            self.set_mode("text")
            self.canvas.select_all_words()
            return True
        if editing:
            return False  # typing fixes OCR mistakes; letters are not shortcuts here
        if keyval in (Gdk.KEY_Tab, Gdk.KEY_ISO_Left_Tab):
            self.set_mode("circle" if self.canvas.mode == "text" else "text")
            return True
        arrows = {Gdk.KEY_Left: "left", Gdk.KEY_Right: "right", Gdk.KEY_Up: "up", Gdk.KEY_Down: "down",
                  Gdk.KEY_Home: "home", Gdk.KEY_End: "end"}
        if keyval in arrows and (self.canvas.picked or self.canvas.mode == "text"):
            if self.canvas.move(arrows[keyval], extend=shift):
                return True
        if ctrl and keyval == Gdk.KEY_c and panel_up:
            self.on_action("copy")
            return True
        shortcuts = {Gdk.KEY_t: "translate", Gdk.KEY_s: "search", Gdk.KEY_l: "lens", Gdk.KEY_i: "image"}
        if panel_up and not ctrl and keyval in shortcuts:
            self.on_action(shortcuts[keyval])
            return True
        return False


def main() -> int:
    return LensApp().run(None)
