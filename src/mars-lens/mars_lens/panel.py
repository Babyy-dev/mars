"""Widgets over the frozen screen, laid out like the phone's circle to search:

  TopBar       close button + key hint, fades in
  SearchPill   bottom pill before you select anything: type to search the web,
               Select text, Translate screen
  ContextPill  floats above the selection: "Select text" for a box, Copy/Translate/Search for text
  Sheet        results, docked to the bottom: thumbnail + query, actions, text, translation
  CodeChip     pinned under QR codes / barcodes found on screen
  Toast        a short message under the top bar

Each is an Appear: it comes and goes on mars-shell's springs (shared/motion.py), and its
look is mars-shell's design system (shared/theme.py, tokens.py).
"""

from collections.abc import Callable

from gi.repository import Gdk, GLib, Gtk, Pango
from mars_shell.shared.motion import Presence
from mars_shell.shared.spinner import Spinner
from mars_shell.shared.tokens import (BODY, CAPTION, CARD, FILL, FONT_MONO, FONT_TEXT, PILL, QUIET_ALPHA,
                                      SECONDARY, SECONDARY_ALPHA, SELECTED, SMALL)

ICON_COPY, ICON_TRANSLATE, ICON_SEARCH, ICON_LENS = "󰆏", "󰗊", "󰍉", "󰥷"
ICON_IMAGE, ICON_SAVE, ICON_CODE, ICON_TEXT, ICON_WEB, ICON_CLOSE = "󰋩", "󰆓", "󰐲", "󱄽", "󰖟", "󰅖"

# (action, icon, label, shortcut shown as a keycap on the button)
ACTIONS = [
    ("lens", ICON_LENS, "Lens", "L"),
    ("search", ICON_SEARCH, "Search", "S"),
    ("copy", ICON_COPY, "Copy text", "⏎"),
    ("translate", ICON_TRANSLATE, "Translate", "T"),
    ("image", ICON_IMAGE, "Copy image", "I"),
    ("save", ICON_SAVE, "Save", "Ctrl S"),
]

# Only what is lens's own: its sizes, the docked sheet, the keycap. The look (glass,
# pills, badges, buttons, fields, text roles, the spinner) is mars-shell's design system
# (shared/theme.py), installed by app.py; the numbers are its tokens.
CSS = f"""
.keycap {{
  font-family: {FONT_MONO}; font-size: {CAPTION}px; color: alpha(@fg, {SECONDARY_ALPHA});
  background-color: alpha(@fg, {FILL}); border-radius: {SMALL}px; padding: 0 5px;
}}

.circle {{ border-radius: {PILL}px; min-width: 44px; min-height: 44px; padding: 0; }}
.hint {{ padding: 0 16px; min-height: 36px; }}

.searchpill {{ padding: 6px; }}
.field-pill {{ background-color: alpha(@fg, {FILL}); border-radius: {PILL}px; padding: 0 6px 0 14px; min-height: 48px; }}
.field-pill entry.search-hero {{ padding: 0 4px; }}
button.badge.big {{ min-width: 44px; min-height: 44px; }}
.field-pill button.badge {{ min-width: 36px; min-height: 36px; }}
button.badge.lang label {{ font-family: {FONT_TEXT}; font-size: {SECONDARY}px; font-weight: 600; }}

.contextpill {{ padding: 4px; }}
.contextpill button.plain, .codechip button.plain {{ border-radius: {PILL}px; padding: 6px 14px; }}
.codechip {{ padding: 4px 4px 4px 14px; }}
.toast {{ padding: 10px 18px; }}

/* the sheet: a card docked to the bottom edge, so only its top corners are round */
.sheet {{ border-radius: {CARD}px {CARD}px 0 0; border-bottom-width: 0; padding: 8px 18px 18px; }}
.grabber {{ min-width: 40px; min-height: 4px; border-radius: {PILL}px; background-color: alpha(@fg, {QUIET_ALPHA}); margin: 2px 0 12px; }}
.sheet .field-pill {{ padding: 4px; }}
.sheet spinner {{ margin: 0 6px; }}
.thumb {{ border-radius: {SMALL}px; margin-left: 4px; }}
.actions {{ margin: 12px 0 4px; }}
.section {{ margin-top: 12px; }}
.section-title {{ margin: 0 4px 4px; }}
.sheet textview, .sheet textview text {{ background: transparent; color: @fg; caret-color: @accent; }}
.sheet textview {{ font-size: {BODY}px; padding: 2px 4px; }}
.sheet textview text selection {{ background-color: alpha(@fg, {SELECTED + SELECTED}); }}
.body-text {{ padding: 2px 4px; }}
"""


def label(text: str = "", *classes: str, **kw) -> Gtk.Label:
    lbl = Gtk.Label(label=text, **kw)
    for cls in classes:
        lbl.add_css_class(cls)
    return lbl


def classed(widget: Gtk.Widget, *classes: str) -> Gtk.Widget:
    for cls in classes:
        widget.add_css_class(cls)
    return widget


def content(icon: str, text: str = "", key: str = "") -> Gtk.Box:
    box = Gtk.Box(spacing=7, halign=Gtk.Align.CENTER)
    box.append(label(icon, "glyph"))
    if text:
        box.append(label(text))
    if key:
        box.append(label(key, "keycap", valign=Gtk.Align.CENTER))
    return box


def natural_size(widget: Gtk.Widget) -> tuple[int, int]:
    """Natural (w, h) without the widget's margins. measure() includes margins, and we use
    margins to position overlays, so measuring them back in would feed back each frame."""
    w = widget.measure(Gtk.Orientation.HORIZONTAL, -1)[1] - widget.get_margin_start() - widget.get_margin_end()
    h = widget.measure(Gtk.Orientation.VERTICAL, -1)[1] - widget.get_margin_top() - widget.get_margin_bottom()
    return w, h


def button(icon: str, text: str, on_click: Callable, *classes: str, key: str = "", tooltip: str = "") -> Gtk.Button:
    btn = classed(Gtk.Button(child=content(icon, text, key), focusable=False), *classes)
    if tooltip:
        btn.set_tooltip_text(tooltip)
    btn.connect("clicked", lambda _b: on_click())
    return btn


def toggle(icon: str, on_toggled: Callable[[bool], None], tooltip: str) -> Gtk.ToggleButton:
    """A round badge that is on (@accent) while active."""
    btn = classed(Gtk.ToggleButton(child=label(icon), focusable=False, tooltip_text=tooltip), "badge", "big")

    def toggled(b):
        (b.add_css_class if b.get_active() else b.remove_css_class)("on")
        on_toggled(b.get_active())

    btn.connect("toggled", toggled)
    return btn


def lang_button(on_lang: Callable[[int], None], *classes: str) -> Gtk.Button:
    """Target language: click for the next one, right-click for the previous."""
    btn = classed(Gtk.Button(child=label(""), focusable=False,
                             tooltip_text="Translate into… (click: next language, right-click: previous)"),
                  *classes)
    btn.connect("clicked", lambda _b: on_lang(1))
    back = Gtk.GestureClick(button=Gdk.BUTTON_SECONDARY)
    back.connect("pressed", lambda *_a: on_lang(-1))
    btn.add_controller(back)
    return btn


class Appear(Presence):
    """One of the widgets over the frozen screen, coming and going on the shared springs
    (Presence: scaled, lifted and faded around an origin). It is what sits in the overlay,
    so its alignment and margins place it; the card inside fills it."""

    def __init__(self, card: Gtk.Widget, halign: Gtk.Align, valign: Gtk.Align,
                 origin=(0.5, 0.5), lift: float = 0.0, shrink: float = 0.90, **margins):
        super().__init__(card, origin=origin, lift=lift, shrink=shrink)
        self.set_halign(halign)
        self.set_valign(valign)
        for side, px in margins.items():  # margin_top=22, ...
            self.set_property(side.replace("_", "-"), px)
        self.shown = False
        self.set_visible(False)

    def set_shown(self, shown: bool) -> None:
        if shown == self.shown:
            return
        self.shown = shown
        if shown:
            self.set_visible(True)
            self.enter()
        else:
            self.leave(then=lambda: self.set_visible(False))


class Toast(Appear):
    """A short message under the top bar."""

    def __init__(self):
        self.text = label("", "glass", "pill", "packed", "toast")
        super().__init__(self.text, Gtk.Align.CENTER, Gtk.Align.START, origin=(0.5, 0.0), lift=-6,
                         margin_top=84)
        self.timer = 0

    def say(self, text: str, ms: int = 2800):
        self.text.set_label(text)
        self.set_shown(True)
        if self.timer:
            GLib.source_remove(self.timer)
        self.timer = GLib.timeout_add(ms, self._hide)

    def _hide(self):
        self.timer = 0
        self.set_shown(False)
        return False


class TopBar(Appear):
    """Close button and a key hint, both on glass so they read over whatever is frozen behind.
    It only fades (shrink 1): it spans the screen, so a scale would sweep across it."""

    def __init__(self, on_close: Callable):
        bar = Gtk.CenterBox()
        close = classed(Gtk.Box(), "glass", "pill")
        close.append(button(ICON_CLOSE, "", on_close, "plain", "circle", tooltip="Close (Esc)"))
        bar.set_start_widget(close)
        hint = classed(Gtk.Box(spacing=10), "glass", "pill", "hint")
        for key, what in (("tab", "text"), ("esc", "close")):
            hint.append(label(key, "keycap", valign=Gtk.Align.CENTER))
            hint.append(label(what, "meta"))
        bar.set_end_widget(hint)
        super().__init__(bar, Gtk.Align.FILL, Gtk.Align.START, shrink=1.0,
                         margin_top=22, margin_start=26, margin_end=26)


class SearchPill(Appear):
    """Before a selection: search field, Select text, Translate screen."""

    def __init__(self, on_search: Callable[[str], None], on_text_mode: Callable[[bool], None],
                 on_translate_screen: Callable[[bool], None], on_lang: Callable[[int], None]):
        pill = classed(Gtk.Box(spacing=8), "glass", "pill", "searchpill")
        field = classed(Gtk.Box(spacing=6, width_request=440), "field-pill")
        field.append(label(ICON_SEARCH, "glyph", valign=Gtk.Align.CENTER))
        self.entry = classed(Gtk.Entry(placeholder_text="Search, or circle something", hexpand=True),
                             "search-hero")
        self.entry.connect("activate", lambda e: on_search(e.get_text().strip()))
        field.append(self.entry)
        pill.append(field)
        self.text_btn = toggle(ICON_TEXT, on_text_mode, "Select text (Tab)")
        pill.append(self.text_btn)
        self.tr_btn = toggle(ICON_TRANSLATE, on_translate_screen, "Translate the screen in place")
        pill.append(self.tr_btn)
        self.lang_btn = lang_button(on_lang, "badge", "big", "lang")
        pill.append(self.lang_btn)
        super().__init__(pill, Gtk.Align.CENTER, Gtk.Align.END, origin=(0.5, 1.0), lift=40,
                         shrink=0.7, margin_bottom=30)


class ContextPill(Appear):
    """Floats above the selection."""

    def __init__(self):
        self.box = classed(Gtk.Box(spacing=2), "glass", "pill", "packed", "contextpill")
        super().__init__(self.box, Gtk.Align.START, Gtk.Align.START, origin=(0.5, 1.0), lift=6, shrink=0.92)
        self.names: tuple = ()

    def set_buttons(self, buttons: list[tuple[str, Callable]]):
        names = tuple(text for text, _ in buttons)
        if names == self.names:
            return
        self.names = names
        while child := self.box.get_first_child():
            self.box.remove(child)
        for text, fn in buttons:
            btn = classed(Gtk.Button(child=label(text), focusable=False), "plain")
            btn.connect("clicked", lambda _b, f=fn: f())
            self.box.append(btn)

    def place(self, box_view: tuple[float, float, float, float], screen_w: int, top_limit: float):
        """Centered above the selection (widget coords x0, y0, x1, y1); below it if there's no room."""
        w, h = natural_size(self)
        x0, y0, x1, y1 = box_view
        left = min(max((x0 + x1) / 2 - w / 2, 16), screen_w - w - 16)
        above = y0 - 16 - h > top_limit
        top = y0 - 16 - h if above else y1 + 22
        # grows out of the side facing the selection
        self.origin, self.lift_px = ((0.5, 1.0), 6) if above else ((0.5, 0.0), -6)
        self.set_margin_start(int(left))
        self.set_margin_top(int(top))


class Sheet(Appear):
    """Results, docked to the bottom edge."""

    def __init__(self, on_action: Callable[[str], None], on_query: Callable[[str], None]):
        card = classed(Gtk.Box(orientation=Gtk.Orientation.VERTICAL), "glass", "sheet")
        super().__init__(card, Gtk.Align.CENTER, Gtk.Align.END, origin=(0.5, 1.0), lift=90, shrink=0.96)
        self.on_action = on_action
        self.translation = ""

        card.append(classed(Gtk.Box(halign=Gtk.Align.CENTER), "grabber"))

        field = classed(Gtk.Box(spacing=10), "field-pill")
        self.thumb = Gtk.Image(pixel_size=40, overflow=Gtk.Overflow.HIDDEN)  # square, see thumbnail()
        self.thumb.add_css_class("thumb")
        field.append(self.thumb)
        self.query = classed(Gtk.Entry(hexpand=True), "search-hero")
        self.query.connect("activate", lambda e: on_query(e.get_text().strip()))
        field.append(self.query)
        self.spinner = Spinner(valign=Gtk.Align.CENTER)
        field.append(self.spinner)
        field.append(button(ICON_SEARCH, "", lambda: on_query(self.query.get_text().strip()),
                            "badge", tooltip="Search (Enter in the field)"))
        card.append(field)

        actions = classed(Gtk.Box(spacing=8, halign=Gtk.Align.CENTER), "actions")
        self.buttons = {}
        for name, icon, text, key in ACTIONS:
            btn = button(icon, text, lambda n=name: on_action(n), "pill", "large", key=key)
            actions.append(btn)
            self.buttons[name] = btn
        card.append(actions)

        body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.scroller = Gtk.ScrolledWindow(child=body, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                           propagate_natural_height=True, max_content_height=240)
        card.append(self.scroller)

        # text found in the selection (editable: fix OCR mistakes before using it)
        self.text_section = classed(Gtk.Box(orientation=Gtk.Orientation.VERTICAL), "section")
        head = classed(Gtk.Box(spacing=8), "section-title")
        head.append(label(ICON_TEXT, "glyph"))
        self.meta = label("", "meta", hexpand=True, xalign=0)
        head.append(self.meta)
        self.text_section.append(head)
        self.buffer = Gtk.TextBuffer()
        self.view = Gtk.TextView(buffer=self.buffer, wrap_mode=Gtk.WrapMode.WORD_CHAR)
        self.text_section.append(self.view)
        self.placeholder = label("", "meta", "body-text", xalign=0, wrap=True)
        self.text_section.append(self.placeholder)

        self.tr_section = classed(Gtk.Box(orientation=Gtk.Orientation.VERTICAL, visible=False), "section")
        tr_head = classed(Gtk.Box(spacing=8), "section-title")
        tr_head.append(label(ICON_TRANSLATE, "glyph"))
        self.tr_meta = label("", "meta", hexpand=True, xalign=0)
        tr_head.append(self.tr_meta)
        self.tr_lang = lang_button(lambda step: on_action("lang+" if step > 0 else "lang-"), "pill")
        tr_head.append(self.tr_lang)
        self.tr_copy = button(ICON_COPY, "Copy", lambda: on_action("copy-translation"), "pill", key="⇧⏎")
        tr_head.append(self.tr_copy)
        self.tr_section.append(tr_head)
        self.tr_text = label("", "body-text", xalign=0, wrap=True, selectable=True, focusable=False,
                             wrap_mode=Pango.WrapMode.WORD_CHAR)
        self.tr_section.append(self.tr_text)
        # translation first: when you ask for one, it's what you want to read
        body.append(self.tr_section)
        body.append(self.text_section)

        self.codes = classed(Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4, visible=False), "section")
        body.append(self.codes)

    # ---- content ----------------------------------------------------------

    def reset(self, texture: Gdk.Texture | None, query: str, placeholder: str):
        self.thumb.set_from_paintable(texture)
        self.query.set_text(query)
        self.query.set_placeholder_text(placeholder)
        self.set_text("", "Reading text…")
        self.meta.set_label("")
        self.set_codes([])
        self.tr_section.set_visible(False)
        self.translation = ""

    def set_busy(self, busy: bool):
        self.spinner.set_spinning(busy)

    def set_text(self, text: str, empty_hint: str = "No text found. Try 󰥷 Lens to search the image."):
        self.buffer.set_text(text)
        self.view.set_visible(bool(text))
        self.placeholder.set_visible(not text)
        self.placeholder.remove_css_class("error")
        if not text:
            self.placeholder.set_label(empty_hint)
        for name in ("copy", "translate"):
            self.buttons[name].set_sensitive(bool(text))

    def set_error(self, message: str):
        self.set_text("", message)
        self.placeholder.add_css_class("error")

    def text(self) -> str:
        return self.buffer.get_text(self.buffer.get_start_iter(), self.buffer.get_end_iter(), False).strip()

    def editing(self) -> bool:
        return self.view.has_focus() or self.query.get_delegate().has_focus()

    def set_codes(self, codes: list[str]):
        while child := self.codes.get_first_child():
            self.codes.remove(child)
        for code in codes:
            row = classed(Gtk.Box(spacing=10), "section-title")
            row.append(label(ICON_CODE, "glyph"))
            row.append(label(code, hexpand=True, xalign=0, selectable=True, focusable=False,
                             ellipsize=Pango.EllipsizeMode.MIDDLE))
            if code.startswith(("http://", "https://")):
                row.append(button(ICON_WEB, "Open", lambda c=code: self.on_action(f"open:{c}"), "pill"))
            row.append(button(ICON_COPY, "Copy", lambda c=code: self.on_action(f"copy:{c}"), "pill"))
            self.codes.append(row)
        self.codes.set_visible(bool(codes))

    def set_translation(self, meta: str, text: str = "", error: bool = False, hint: bool = False):
        """error: red message. hint: dim message, nothing to copy (e.g. already in that language)."""
        self.tr_section.set_visible(True)
        self.tr_meta.set_label(meta)
        self.tr_text.set_label(text)
        self.tr_text.set_visible(bool(text))
        (self.tr_text.add_css_class if error else self.tr_text.remove_css_class)("error")
        (self.tr_text.add_css_class if hint else self.tr_text.remove_css_class)("meta")
        self.translation = "" if error or hint else text
        self.tr_copy.set_visible(bool(self.translation))
        self.scroller.get_vadjustment().set_value(0)


class CodeChip(Appear):
    """Pinned under a QR code / barcode found on screen: its content, Open, Copy."""

    def __init__(self, code: str, on_action: Callable[[str], None]):
        chip = classed(Gtk.Box(spacing=8), "glass", "pill", "packed", "codechip")
        chip.append(label(ICON_CODE, "glyph", valign=Gtk.Align.CENTER))
        chip.append(label(code, max_width_chars=34, ellipsize=Pango.EllipsizeMode.MIDDLE))
        if code.startswith(("http://", "https://")):
            chip.append(button(ICON_WEB, "Open", lambda: on_action(f"open:{code}"), "plain"))
        chip.append(button(ICON_COPY, "Copy", lambda: on_action(f"copy:{code}"), "plain"))
        super().__init__(chip, Gtk.Align.START, Gtk.Align.START, origin=(0.5, 0.0), lift=-6, shrink=0.92)

    def place(self, box_view: tuple[float, float, float, float], screen_w: int, screen_h: int):
        """Centered under the code (widget coords x0, y0, x1, y1), or above it if there's no room."""
        w, h = natural_size(self)
        x0, y0, x1, y1 = box_view
        left = min(max((x0 + x1) / 2 - w / 2, 16), screen_w - w - 16)
        top = y1 + 18 if y1 + 18 + h < screen_h - 110 else y0 - 18 - h
        self.set_margin_start(int(left))
        self.set_margin_top(int(max(top, 16)))
