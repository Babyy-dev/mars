"""Widgets over the frozen screen, laid out like the phone's circle to search:

  TopBar       close button + key hint, fades in
  SearchPill   bottom pill before you select anything (springs up): type to search the web,
               Select text, Translate screen
  ContextPill  floats above the selection: "Select text" for a box, Copy/Translate/Search for text
  Sheet        results, slides up from the bottom: thumbnail + query, actions, text, translation
  CodeChip     pinned under QR codes / barcodes found on screen
"""

from collections.abc import Callable

from gi.repository import Gdk, GLib, Gtk, Pango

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

CSS = """
.lens-ui label { color: @fg; font-family: 'GeistMono Nerd Font', monospace; font-size: 14px; }
.lens-ui .icon { font-family: 'Symbols Nerd Font', 'GeistMono Nerd Font'; font-size: 17px; }
.lens-ui .dim { color: alpha(@fg, 0.55); font-size: 12px; }
.lens-ui .key { color: alpha(@fg, 0.6); background-color: alpha(@fg, 0.08); font-size: 10px; border-radius: 5px; padding: 0 5px; }
.lens-ui .error { color: @red; }

.lens-ui button {
  background: transparent; border: none; box-shadow: none; min-height: 0; min-width: 0;
  transition: background-color 150ms ease;
}

/* dark glass, like the phone's controls */
.glass {
  background-color: alpha(shade(@bg, 0.55), 0.82);
  backdrop-filter: blur(20px);
  box-shadow: 0 4px 18px alpha(black, 0.45);
}

@keyframes fade-in { from { opacity: 0; } to { opacity: 1; } }
@keyframes spring-up {
  0%   { opacity: 0; transform: translateY(90px) scale(0.55, 0.7); }
  55%  { opacity: 1; transform: translateY(-8px) scale(1.02, 1.02); }
  80%  { transform: translateY(2px) scale(0.995, 0.995); }
  100% { opacity: 1; transform: none; }
}
@keyframes pop-in {
  from { opacity: 0; transform: translateY(6px) scale(0.92); }
  to   { opacity: 1; transform: none; }
}
@keyframes sheet-up {
  from { transform: translateY(420px); }
  to   { transform: none; }
}
@keyframes sweep {
  from { background-position: -50% 0; }
  to   { background-position: 150% 0; }
}

.topbar { animation: fade-in 260ms ease-out 140ms both; }
.lens-ui button.glass { background-color: alpha(shade(@bg, 0.55), 0.82); }
.lens-ui .circle-btn { border-radius: 999px; min-width: 44px; min-height: 44px; padding: 0; }
.lens-ui .circle-btn.glass:hover { background-color: alpha(shade(@bg, 0.8), 0.95); }
.hint { border-radius: 999px; padding: 0 16px; min-height: 36px; }
.lens-ui .key-cap { font-size: 11px; color: @fg; background-color: alpha(@fg, 0.12); border-radius: 6px; padding: 1px 6px; }

.searchpill { border-radius: 999px; padding: 7px; animation: spring-up 520ms ease-out both; }
.pill-field { background-color: alpha(@bg_alt, 0.95); border-radius: 999px; padding: 0 6px 0 16px; min-height: 48px; }
.lens-ui entry {
  background: transparent; border: none; box-shadow: none; outline: none; min-height: 40px;
  color: @fg; caret-color: @accent; font-family: 'GeistMono Nerd Font', monospace; font-size: 15px;
}
.lens-ui entry > text > placeholder { color: alpha(@fg, 0.5); }
.lens-ui .round { border-radius: 999px; min-width: 48px; min-height: 48px; background-color: alpha(@bg_alt, 0.95); }
.lens-ui .round:hover, .lens-ui .round:checked { background-color: @surface; }
.lens-ui .round:checked label { color: @accent; }
.pill-field .round { min-width: 40px; min-height: 40px; background: transparent; }

.contextpill { border-radius: 999px; padding: 4px; animation: pop-in 180ms ease-out both; }
.lens-ui.contextpill button { border-radius: 999px; padding: 8px 16px; }
.lens-ui.contextpill button:hover { background-color: alpha(@fg, 0.1); }

.sheet {
  background-color: alpha(@bg, 0.97);
  border-radius: 28px 28px 0 0;
  border: 1px solid alpha(@fg, 0.14); border-bottom: none;
  padding: 8px 18px 18px;
  box-shadow: 0 -6px 30px alpha(black, 0.5);
  animation: sheet-up 340ms cubic-bezier(0.2, 0.9, 0.25, 1) both;
}
.grabber { min-width: 40px; min-height: 4px; border-radius: 999px; background-color: alpha(@fg, 0.3); margin: 2px 0 12px; }
.sheet .pill-field { padding: 4px 4px 4px 4px; }
.thumb { border-radius: 12px; margin-left: 4px; }
.progress { min-height: 2px; margin: 8px 24px 0; background-color: transparent; }
.progress.busy {
  background-image: linear-gradient(90deg, transparent, @accent, transparent);
  background-size: 40% 100%; background-repeat: no-repeat;
  animation: sweep 1.1s linear infinite;
}
.actions { margin: 12px 0 4px; }
.lens-ui .chip-btn { border: 1px solid alpha(@fg, 0.2); border-radius: 999px; padding: 6px 13px; }
.lens-ui .chip-btn:hover { background-color: alpha(@fg, 0.08); border-color: alpha(@fg, 0.4); }
.lens-ui .chip-btn:disabled { opacity: 0.35; }
.lens-ui .chip-btn.small { padding: 2px 10px; }
.section { margin-top: 12px; }
.section-title { margin: 0 4px 4px; }
.sheet textview, .sheet textview text { background: transparent; color: @fg; caret-color: @accent; }
.sheet textview { font-family: 'GeistMono Nerd Font', monospace; font-size: 14px; padding: 2px 4px; }
.sheet textview text selection { background-color: alpha(@accent, 0.35); }
.body-text { padding: 2px 4px; }

.lens-ui .lang { min-width: 48px; }
.lens-ui .lang label { font-size: 12px; font-weight: bold; }
.lens-ui .lang.small { min-width: 0; min-height: 0; background: transparent; }
.lens-ui .lang.small label { font-weight: normal; }
.toast { border-radius: 999px; padding: 10px 18px; animation: pop-in 180ms ease-out both; }

.codechip { border-radius: 999px; padding: 4px 5px 4px 14px; animation: pop-in 220ms ease-out both; }
.lens-ui.codechip button { border-radius: 999px; padding: 3px 12px; }
.lens-ui.codechip button:hover { background-color: alpha(@fg, 0.1); }
"""


def label(text: str = "", *classes: str, **kw) -> Gtk.Label:
    lbl = Gtk.Label(label=text, **kw)
    for cls in classes:
        lbl.add_css_class(cls)
    return lbl


def content(icon: str, text: str = "", key: str = "") -> Gtk.Box:
    box = Gtk.Box(spacing=7, halign=Gtk.Align.CENTER)
    box.append(label(icon, "icon"))
    if text:
        box.append(label(text))
    if key:
        box.append(label(key, "key"))
    return box


def natural_size(widget: Gtk.Widget) -> tuple[int, int]:
    """Natural (w, h) without the widget's margins. measure() includes margins, and we use
    margins to position overlays, so measuring them back in would feed back each frame."""
    w = widget.measure(Gtk.Orientation.HORIZONTAL, -1)[1] - widget.get_margin_start() - widget.get_margin_end()
    h = widget.measure(Gtk.Orientation.VERTICAL, -1)[1] - widget.get_margin_top() - widget.get_margin_bottom()
    return w, h


def button(icon: str, text: str, on_click: Callable, *classes: str, key: str = "", tooltip: str = "") -> Gtk.Button:
    btn = Gtk.Button(child=content(icon, text, key), focusable=False)
    for cls in classes:
        btn.add_css_class(cls)
    if tooltip:
        btn.set_tooltip_text(tooltip)
    btn.connect("clicked", lambda _b: on_click())
    return btn


def lang_button(on_lang: Callable[[int], None], *classes: str) -> Gtk.Button:
    """Target language: click for the next one, right-click for the previous."""
    btn = Gtk.Button(child=label(""), focusable=False,
                     tooltip_text="Translate into… (click: next language, right-click: previous)")
    btn.add_css_class("round")
    btn.add_css_class("lang")
    for cls in classes:
        btn.add_css_class(cls)
    btn.connect("clicked", lambda _b: on_lang(1))
    back = Gtk.GestureClick(button=Gdk.BUTTON_SECONDARY)
    back.connect("pressed", lambda *_a: on_lang(-1))
    btn.add_controller(back)
    return btn


class Toast(Gtk.Label):
    """A short message under the top bar."""

    def __init__(self):
        super().__init__(halign=Gtk.Align.CENTER, valign=Gtk.Align.START, margin_top=84, visible=False)
        self.add_css_class("lens-ui")
        self.add_css_class("glass")
        self.add_css_class("toast")
        self.timer = 0

    def show(self, text: str, ms: int = 2800):
        self.set_label(text)
        self.set_visible(True)
        if self.timer:
            GLib.source_remove(self.timer)
        self.timer = GLib.timeout_add(ms, self._hide)

    def _hide(self):
        self.timer = 0
        self.set_visible(False)
        return False


class TopBar(Gtk.CenterBox):
    """Close button and a key hint, both on glass so they read over whatever is frozen behind."""

    def __init__(self, on_close: Callable):
        super().__init__(valign=Gtk.Align.START, margin_top=22, margin_start=26, margin_end=26)
        self.add_css_class("lens-ui")
        self.add_css_class("topbar")
        self.set_start_widget(button(ICON_CLOSE, "", on_close, "circle-btn", "glass", tooltip="Close (Esc)"))
        hint = Gtk.Box(spacing=10)
        hint.add_css_class("glass")
        hint.add_css_class("hint")
        for key, what in (("tab", "text"), ("esc", "close")):
            hint.append(label(key, "key-cap"))
            hint.append(label(what, "dim"))
        self.set_end_widget(hint)


class SearchPill(Gtk.Box):
    """Before a selection: search field, Select text, Translate screen."""

    def __init__(self, on_search: Callable[[str], None], on_text_mode: Callable[[bool], None],
                 on_translate_screen: Callable[[bool], None], on_lang: Callable[[int], None]):
        super().__init__(spacing=8, halign=Gtk.Align.CENTER, valign=Gtk.Align.END, margin_bottom=30)
        self.add_css_class("lens-ui")
        self.add_css_class("glass")
        self.add_css_class("searchpill")
        field = Gtk.Box(spacing=10, width_request=440)
        field.add_css_class("pill-field")
        field.append(label(ICON_SEARCH, "icon"))
        self.entry = Gtk.Entry(placeholder_text="Search, or circle something", hexpand=True)
        self.entry.connect("activate", lambda e: on_search(e.get_text().strip()))
        field.append(self.entry)
        self.append(field)
        self.text_btn = Gtk.ToggleButton(child=content(ICON_TEXT), focusable=False,
                                         tooltip_text="Select text (Tab)")
        self.text_btn.add_css_class("round")
        self.text_btn.connect("toggled", lambda b: on_text_mode(b.get_active()))
        self.append(self.text_btn)
        self.tr_btn = Gtk.ToggleButton(child=content(ICON_TRANSLATE), focusable=False,
                                       tooltip_text="Translate the screen in place")
        self.tr_btn.add_css_class("round")
        self.tr_btn.connect("toggled", lambda b: on_translate_screen(b.get_active()))
        self.append(self.tr_btn)
        self.lang_btn = lang_button(on_lang)
        self.append(self.lang_btn)


class ContextPill(Gtk.Box):
    """Floats above the selection."""

    def __init__(self):
        super().__init__(spacing=2, halign=Gtk.Align.START, valign=Gtk.Align.START)
        self.add_css_class("lens-ui")
        self.add_css_class("glass")
        self.add_css_class("contextpill")
        self.names: tuple = ()

    def set_buttons(self, buttons: list[tuple[str, Callable]]):
        names = tuple(text for text, _ in buttons)
        if names == self.names:
            return
        self.names = names
        while child := self.get_first_child():
            self.remove(child)
        for text, fn in buttons:
            btn = Gtk.Button(child=label(text), focusable=False)
            btn.connect("clicked", lambda _b, f=fn: f())
            self.append(btn)

    def place(self, box_view: tuple[float, float, float, float], screen_w: int, top_limit: float):
        """Centered above the selection (widget coords x0, y0, x1, y1); below it if there's no room."""
        w, h = natural_size(self)
        x0, y0, x1, y1 = box_view
        left = min(max((x0 + x1) / 2 - w / 2, 16), screen_w - w - 16)
        top = y0 - 16 - h if y0 - 16 - h > top_limit else y1 + 22
        self.set_margin_start(int(left))
        self.set_margin_top(int(top))


class Sheet(Gtk.Box):
    """Results, docked to the bottom edge."""

    def __init__(self, on_action: Callable[[str], None], on_query: Callable[[str], None]):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, halign=Gtk.Align.CENTER,
                         valign=Gtk.Align.END)
        self.add_css_class("lens-ui")
        self.add_css_class("sheet")
        self.on_action = on_action
        self.translation = ""

        grabber = Gtk.Box(halign=Gtk.Align.CENTER)
        grabber.add_css_class("grabber")
        self.append(grabber)

        field = Gtk.Box(spacing=10)
        field.add_css_class("pill-field")
        self.thumb = Gtk.Image(pixel_size=40, overflow=Gtk.Overflow.HIDDEN)  # square, see thumbnail()
        self.thumb.add_css_class("thumb")
        field.append(self.thumb)
        self.query = Gtk.Entry(hexpand=True)
        self.query.connect("activate", lambda e: on_query(e.get_text().strip()))
        field.append(self.query)
        field.append(button(ICON_SEARCH, "", lambda: on_query(self.query.get_text().strip()),
                            "round", tooltip="Search (Enter in the field)"))
        self.append(field)
        self.progress = Gtk.Box()
        self.progress.add_css_class("progress")
        self.append(self.progress)

        actions = Gtk.Box(spacing=8, halign=Gtk.Align.CENTER)
        actions.add_css_class("actions")
        self.buttons = {}
        for name, icon, text, key in ACTIONS:
            btn = button(icon, text, lambda n=name: on_action(n), "chip-btn", key=key)
            actions.append(btn)
            self.buttons[name] = btn
        self.append(actions)

        body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.scroller = Gtk.ScrolledWindow(child=body, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                           propagate_natural_height=True, max_content_height=240)
        self.append(self.scroller)

        # text found in the selection (editable: fix OCR mistakes before using it)
        self.text_section = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.text_section.add_css_class("section")
        head = Gtk.Box(spacing=8)
        head.add_css_class("section-title")
        head.append(label(ICON_TEXT, "icon"))
        self.meta = label("", "dim", hexpand=True, xalign=0)
        head.append(self.meta)
        self.text_section.append(head)
        self.buffer = Gtk.TextBuffer()
        self.view = Gtk.TextView(buffer=self.buffer, wrap_mode=Gtk.WrapMode.WORD_CHAR)
        self.text_section.append(self.view)
        self.placeholder = label("", "dim", "body-text", xalign=0, wrap=True)
        self.text_section.append(self.placeholder)

        self.tr_section = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, visible=False)
        self.tr_section.add_css_class("section")
        tr_head = Gtk.Box(spacing=8)
        tr_head.add_css_class("section-title")
        tr_head.append(label(ICON_TRANSLATE, "icon"))
        self.tr_meta = label("", "dim", hexpand=True, xalign=0)
        tr_head.append(self.tr_meta)
        self.tr_lang = lang_button(lambda step: on_action("lang+" if step > 0 else "lang-"), "chip-btn", "small")
        tr_head.append(self.tr_lang)
        self.tr_copy = button(ICON_COPY, "Copy", lambda: on_action("copy-translation"), "chip-btn", "small", key="⇧⏎")
        tr_head.append(self.tr_copy)
        self.tr_section.append(tr_head)
        self.tr_text = label("", "body-text", xalign=0, wrap=True, selectable=True, focusable=False,
                             wrap_mode=Pango.WrapMode.WORD_CHAR)
        self.tr_section.append(self.tr_text)
        # translation first: when you ask for one, it's what you want to read
        body.append(self.tr_section)
        body.append(self.text_section)

        self.codes = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4, visible=False)
        self.codes.add_css_class("section")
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
        (self.progress.add_css_class if busy else self.progress.remove_css_class)("busy")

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
            row = Gtk.Box(spacing=10)
            row.add_css_class("section-title")
            row.append(label(ICON_CODE, "icon"))
            row.append(label(code, hexpand=True, xalign=0, selectable=True, focusable=False,
                             ellipsize=Pango.EllipsizeMode.MIDDLE))
            if code.startswith(("http://", "https://")):
                row.append(button(ICON_WEB, "Open", lambda c=code: self.on_action(f"open:{c}"), "chip-btn", "small"))
            row.append(button(ICON_COPY, "Copy", lambda c=code: self.on_action(f"copy:{c}"), "chip-btn", "small"))
            self.codes.append(row)
        self.codes.set_visible(bool(codes))

    def set_translation(self, meta: str, text: str = "", error: bool = False, hint: bool = False):
        """error: red message. hint: dim message, nothing to copy (e.g. already in that language)."""
        self.tr_section.set_visible(True)
        self.tr_meta.set_label(meta)
        self.tr_text.set_label(text)
        self.tr_text.set_visible(bool(text))
        (self.tr_text.add_css_class if error else self.tr_text.remove_css_class)("error")
        (self.tr_text.add_css_class if hint else self.tr_text.remove_css_class)("dim")
        self.translation = "" if error or hint else text
        self.tr_copy.set_visible(bool(self.translation))
        self.scroller.get_vadjustment().set_value(0)


class CodeChip(Gtk.Box):
    """Pinned under a QR code / barcode found on screen: its content, Open, Copy."""

    def __init__(self, code: str, on_action: Callable[[str], None]):
        super().__init__(spacing=8, halign=Gtk.Align.START, valign=Gtk.Align.START)
        self.add_css_class("lens-ui")
        self.add_css_class("glass")
        self.add_css_class("codechip")
        self.append(label(ICON_CODE, "icon"))
        self.append(label(code, max_width_chars=34, ellipsize=Pango.EllipsizeMode.MIDDLE))
        if code.startswith(("http://", "https://")):
            self.append(button(ICON_WEB, "Open", lambda: on_action(f"open:{code}")))
        self.append(button(ICON_COPY, "Copy", lambda: on_action(f"copy:{code}")))

    def place(self, box_view: tuple[float, float, float, float], screen_w: int, screen_h: int):
        """Centered under the code (widget coords x0, y0, x1, y1), or above it if there's no room."""
        w, h = natural_size(self)
        x0, y0, x1, y1 = box_view
        left = min(max((x0 + x1) / 2 - w / 2, 16), screen_w - w - 16)
        top = y1 + 18 if y1 + 18 + h < screen_h - 110 else y0 - 18 - h
        self.set_margin_start(int(left))
        self.set_margin_top(int(max(top, 16)))
