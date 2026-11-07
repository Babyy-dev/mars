"""Result panel (text, translation, codes, actions) and the mode pill. Styled like mars-clipboard."""

from collections.abc import Callable

from gi.repository import Gtk, Pango

ICON_COPY, ICON_TRANSLATE, ICON_SEARCH, ICON_LENS = "󰆏", "󰗊", "󰍉", "󰥷"
ICON_IMAGE, ICON_SAVE, ICON_CODE, ICON_CIRCLE, ICON_TEXT = "󰋩", "󰆓", "󰐲", "󰝦", "󱄽"
ICON_WEB = "󰖟"

# (action, icon, label, key hint)
ACTIONS = [
    ("copy", ICON_COPY, "Copy", "⏎"),
    ("translate", ICON_TRANSLATE, "Translate", "t"),
    ("search", ICON_SEARCH, "Search", "s"),
    ("lens", ICON_LENS, "Lens", "l"),
    ("image", ICON_IMAGE, "Image", "i"),
    ("save", ICON_SAVE, "Save", "^s"),
]

CSS = """
.panel, .modebar, .chip {
  background-color: alpha(@bg, 0.85);
  backdrop-filter: blur(20px);  /* GTK 4.24 owns blur (ext-background-effect); Hyprland rules can't */
  border: 1px solid @fg;
  box-shadow: 0 0 10px black;
}
.panel {
  border-radius: 28px;
  padding: 14px 14px 12px;
  animation: rise 220ms ease-out;
}
@keyframes rise {
  from { opacity: 0; transform: translateY(12px) scale(0.98); }
  to   { opacity: 1; transform: none; }
}
.panel label, .modebar label, .chip label { color: @fg; font-family: 'GeistMono Nerd Font', monospace; font-size: 14px; }
.panel .icon, .modebar .icon, .chip .icon { font-family: 'Symbols Nerd Font', 'GeistMono Nerd Font'; font-size: 17px; }
.panel .header { padding: 0 16px 0 13px; min-height: 30px; }
.panel .title { font-size: 15px; }
.panel .meta, .panel .key, .modebar .key { font-size: 11px; color: alpha(@fg, 0.55); }
.panel .divider { min-height: 1px; background-color: alpha(@fg, 0.12); margin: 10px 0; }

.panel textview, .panel textview text { background: transparent; color: @fg; caret-color: @accent; }
.panel textview { font-family: 'GeistMono Nerd Font', monospace; font-size: 14px; padding: 2px 16px; }
.panel textview text selection { background-color: alpha(@accent, 0.35); }
.panel .placeholder { color: alpha(@fg, 0.55); padding: 4px 16px; }
.panel .translation { padding: 2px 16px; }
.panel .error { color: @red; }
.panel .code { padding: 2px 16px; }

.panel .actions { margin-top: 12px; }
.panel button, .modebar button, .chip button {
  background: transparent;
  border: 1px solid alpha(@fg, 0.22);
  border-radius: 999px;
  box-shadow: none;
  padding: 5px 12px;
  min-height: 0;
  transition: background-color 150ms ease, border-color 150ms ease;
}
.panel button:hover, .modebar button:hover, .chip button:hover { background-color: alpha(@fg, 0.08); border-color: alpha(@fg, 0.45); }
.panel button:active { background-color: alpha(@fg, 0.16); }
.panel button:disabled { opacity: 0.35; }
.panel button.small { padding: 1px 10px; }

.modebar { border-radius: 999px; padding: 5px; }
.chip { border-radius: 999px; padding: 4px 5px 4px 14px; animation: rise 220ms ease-out; }
.chip button { padding: 3px 12px; }
.modebar button { border-color: transparent; padding: 4px 14px; }
.modebar button:checked { background-color: alpha(@fg, 0.14); border-color: alpha(@fg, 0.45); }
.modebar .hint { padding: 0 12px 0 8px; }
"""


def label(text: str = "", *classes: str, **kw) -> Gtk.Label:
    lbl = Gtk.Label(label=text, **kw)
    for cls in classes:
        lbl.add_css_class(cls)
    return lbl


def divider() -> Gtk.Box:
    box = Gtk.Box()
    box.add_css_class("divider")
    return box


def pill(icon: str, text: str, key: str = "") -> Gtk.Button:
    box = Gtk.Box(spacing=7)
    box.append(label(icon, "icon"))
    box.append(label(text))
    if key:
        box.append(label(key, "key"))
    return Gtk.Button(child=box, focusable=False)


class Panel(Gtk.Box):
    def __init__(self, on_action: Callable[[str], None]):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, width_request=660)
        self.add_css_class("panel")
        self.on_action = on_action

        header = Gtk.Box(spacing=10)
        header.add_css_class("header")
        self.kind = label(ICON_CIRCLE, "icon")
        self.title = label("Selection", "title", hexpand=True, xalign=0)
        self.meta = label("", "meta")
        for w in (self.kind, self.title, self.meta):
            header.append(w)
        self.append(header)
        self.append(divider())

        self.buffer = Gtk.TextBuffer()
        view = Gtk.TextView(buffer=self.buffer, wrap_mode=Gtk.WrapMode.WORD_CHAR)
        self.view = view
        self.scroller = Gtk.ScrolledWindow(
            child=view, hscrollbar_policy=Gtk.PolicyType.NEVER,
            propagate_natural_height=True, max_content_height=220,
        )
        self.append(self.scroller)
        self.placeholder = label("", "placeholder", xalign=0, wrap=True)
        self.append(self.placeholder)

        self.codes = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4, visible=False)
        self.append(self.codes)

        self.tr_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, visible=False)
        self.tr_box.append(divider())
        tr_head = Gtk.Box(spacing=10)
        tr_head.add_css_class("header")
        tr_head.append(label(ICON_TRANSLATE, "icon"))
        self.tr_meta = label("", "meta", hexpand=True, xalign=0)
        tr_head.append(self.tr_meta)
        self.tr_copy = self._small(ICON_COPY, "Copy", "copy-translation", "⇧⏎")
        tr_head.append(self.tr_copy)
        self.tr_box.append(tr_head)
        self.tr_text = label("", "translation", xalign=0, wrap=True, selectable=True,
                             wrap_mode=Pango.WrapMode.WORD_CHAR, focusable=False)
        self.tr_box.append(self.tr_text)
        self.append(self.tr_box)

        actions = Gtk.Box(spacing=8, homogeneous=True)
        actions.add_css_class("actions")
        self.buttons = {}
        for name, icon, text, key in ACTIONS:
            btn = pill(icon, text, key)
            btn.connect("clicked", lambda _b, n=name: on_action(n))
            actions.append(btn)
            self.buttons[name] = btn
        self.append(actions)
        self.translation = ""

    def _small(self, icon: str, text: str, action: str, key: str = "") -> Gtk.Button:
        btn = pill(icon, text, key)
        btn.add_css_class("small")
        btn.connect("clicked", lambda _b: self.on_action(action))
        return btn

    # ---- content ----------------------------------------------------------

    def reset(self, icon: str, title: str, meta: str = ""):
        self.kind.set_label(icon)
        self.title.set_label(title)
        self.meta.set_label(meta)
        self.set_text("")
        self.placeholder.set_label("Reading text…")
        self.placeholder.remove_css_class("error")
        self.set_codes([])
        self.tr_box.set_visible(False)
        self.tr_copy.set_visible(False)
        self.translation = ""

    def set_text(self, text: str, empty_hint: str = "No text found. Try 󰥷 Lens for an image search."):
        self.buffer.set_text(text)
        self.scroller.set_visible(bool(text))
        self.placeholder.set_visible(not text)
        if not text:
            self.placeholder.set_label(empty_hint)
        for name in ("copy", "translate", "search"):
            self.buttons[name].set_sensitive(bool(text))

    def set_error(self, message: str):
        self.set_text("")
        self.placeholder.set_label(message)
        self.placeholder.add_css_class("error")

    def text(self) -> str:
        return self.buffer.get_text(self.buffer.get_start_iter(), self.buffer.get_end_iter(), False).strip()

    def set_codes(self, codes: list[str]):
        while child := self.codes.get_first_child():
            self.codes.remove(child)
        for code in codes:
            row = Gtk.Box(spacing=10)
            row.add_css_class("code")
            row.append(label(ICON_CODE, "icon"))
            row.append(label(code, hexpand=True, xalign=0, selectable=True, focusable=False,
                             ellipsize=Pango.EllipsizeMode.MIDDLE))
            if code.startswith(("http://", "https://")):
                row.append(self._small(ICON_WEB, "Open", f"open:{code}"))
            row.append(self._small(ICON_COPY, "Copy", f"copy:{code}"))
            self.codes.append(row)
        self.codes.set_visible(bool(codes))

    def set_translation(self, meta: str, text: str = "", error: bool = False):
        self.tr_box.set_visible(True)
        self.tr_meta.set_label(meta)
        self.tr_text.set_label(text)
        self.tr_text.set_visible(bool(text))
        (self.tr_text.add_css_class if error else self.tr_text.remove_css_class)("error")
        self.translation = "" if error else text
        self.tr_copy.set_visible(bool(self.translation))


class ModeBar(Gtk.Box):
    """Circle / Text toggle at the top of the screen."""

    def __init__(self, on_mode: Callable[[str], None]):
        super().__init__(spacing=4, halign=Gtk.Align.CENTER, valign=Gtk.Align.START, margin_top=24)
        self.add_css_class("modebar")
        self.circle = Gtk.ToggleButton(child=self._content(ICON_CIRCLE, "Circle"), active=True, focusable=False)
        self.text = Gtk.ToggleButton(child=self._content(ICON_TEXT, "Text"), group=self.circle, focusable=False)
        self.circle.connect("toggled", lambda b: b.get_active() and on_mode("circle"))
        self.text.connect("toggled", lambda b: b.get_active() and on_mode("text"))
        self.append(self.circle)
        self.append(self.text)
        self.append(label("tab switch · esc close", "key", "hint"))

    @staticmethod
    def _content(icon, text):
        box = Gtk.Box(spacing=7)
        box.append(label(icon, "icon"))
        box.append(label(text))
        return box

    def set_mode(self, mode: str):
        (self.text if mode == "text" else self.circle).set_active(True)

    def set_text_status(self, status: str):
        self.text.set_tooltip_text(status or None)


class CodeChip(Gtk.Box):
    """Pinned under a QR code / barcode found on screen: its content, Open, Copy."""

    def __init__(self, code: str, on_action: Callable[[str], None]):
        super().__init__(spacing=8, halign=Gtk.Align.START, valign=Gtk.Align.START)
        self.add_css_class("chip")
        self.append(label(ICON_CODE, "icon"))
        self.append(label(code, max_width_chars=34, ellipsize=Pango.EllipsizeMode.MIDDLE))
        buttons = [(ICON_WEB, "Open", f"open:{code}")] if code.startswith(("http://", "https://")) else []
        buttons.append((ICON_COPY, "Copy", f"copy:{code}"))
        for icon, text, action in buttons:
            btn = pill(icon, text)
            btn.connect("clicked", lambda _b, a=action: on_action(a))
            self.append(btn)

    def place(self, box: tuple[float, float, float, float], screen_w: int, screen_h: int):
        """Centered under the code (x0, y0, x1, y1), or above it if there's no room below."""
        w = self.measure(Gtk.Orientation.HORIZONTAL, -1)[1]
        h = self.measure(Gtk.Orientation.VERTICAL, w)[1]
        x0, y0, x1, y1 = box
        left = min(max((x0 + x1) / 2 - w / 2, 16), screen_w - w - 16)
        top = y1 + 18 if y1 + 18 + h < screen_h - 16 else y0 - 18 - h
        self.set_margin_start(int(left))
        self.set_margin_top(int(max(top, 16)))
