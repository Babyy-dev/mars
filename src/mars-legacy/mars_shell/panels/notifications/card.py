"""One notification as a card, the same in a toast and in the center:

    [icon]  App                       2m ago   (an x in its place on hover)
            Summary
            Body, up to a few lines
            [Action] [Action] [Copy 123456]

Clicking it is the app's default action; swiping it sideways, its x or a right-click
dismisses it."""

import re

from gi.repository import GdkPixbuf, GLib, Gdk, Gtk, Pango

from mars_shell.shared.swipe import Swipe

from .model import CRITICAL, Note, ago

THUMB = 40      # px, the picture or icon box
THUMB_PX = 160  # px, what a picture is scaled to (2x the box, for the output's scale)
GLYPH_CLOSE = "\U000F0156"
GLYPH_BELL = "\U000F009A"


def texture(note: Note):
    """The note's picture as a small texture, made once (screenshots are big)."""
    if getattr(note, "texture", None) is not None or note.image is None:
        return getattr(note, "texture", None)
    img, pb = note.image, None
    try:
        if img.path:
            pb = GdkPixbuf.Pixbuf.new_from_file_at_scale(img.path, THUMB_PX, THUMB_PX, True)
        elif img.data is not None:
            pb = GdkPixbuf.Pixbuf.new_from_bytes(img.data, GdkPixbuf.Colorspace.RGB, img.alpha, 8,
                                                 img.width, img.height, img.rowstride)
            scale = min(1.0, THUMB_PX / max(img.width, img.height, 1))
            if scale < 1:
                pb = pb.scale_simple(max(1, int(img.width * scale)), max(1, int(img.height * scale)),
                                     GdkPixbuf.InterpType.BILINEAR)
    except GLib.Error:
        pb = None
    if pb is not None:  # a square from the middle, like a photo's thumbnail
        side = min(pb.get_width(), pb.get_height())
        pb = pb.new_subpixbuf((pb.get_width() - side) // 2, (pb.get_height() - side) // 2, side, side).copy()
    note.texture = Gdk.Texture.new_for_pixbuf(pb) if pb else None
    note.image = None  # the raw pixels aren't needed any more
    return note.texture


def markup(body: str) -> str:
    """The body as Pango markup: the spec's <b> <i> <u> <a href>; anything else, or
    text that isn't valid markup, shown as plain text. Line breaks become spaces: a
    label's line cap counts per paragraph, so a many-paragraph body would grow unbounded."""
    text = re.sub(r"<img[^>]*>", "", body, flags=re.I)
    text = re.sub(r"<br\s*/?>", "\n", text, flags=re.I).strip()
    text = re.sub(r"\s*\n\s*", " ", text)
    try:
        Pango.parse_markup(text, -1, "\0")
        return text
    except GLib.Error:
        return GLib.markup_escape_text(re.sub(r"<[^>]+>", "", text))


class Card(Swipe):
    """handlers: an object with activate(note), action(note, key), copy_code(note),
    dismiss(note). A toast's goes off toward the screen's edge only; the center's either
    way, and its room in the list closes up after it."""

    def __init__(self, note: Note, handlers, glass: bool, lines: int = 4, classes=()):
        self.box = Gtk.Box(spacing=12, css_classes=["note", "glass" if glass else "fill", *classes])
        super().__init__(self.box, on_away=lambda: handlers.dismiss(note), collapse=not glass,
                         ways=(-1,) if glass else (-1, 1))
        self.note, self.handlers = note, handlers
        if note.urgency == CRITICAL:
            self.box.add_css_class("critical")

        self.box.append(self.lead(note))
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, hexpand=True)
        top = Gtk.Box(spacing=6)
        top.append(Gtk.Label(label=note.app, css_classes=["caption"], xalign=0, hexpand=True,
                             ellipsize=Pango.EllipsizeMode.END))
        # the time, and over it the x (a shared button.icon) that takes its place on hover
        self.when = Gtk.Label(label=ago(note.at), css_classes=["caption", "num", "when"], xalign=1)
        corner = Gtk.Overlay(child=self.when)
        close = Gtk.Button(label=GLYPH_CLOSE, css_classes=["icon", "close"], halign=Gtk.Align.END,
                           valign=Gtk.Align.CENTER, tooltip_text="Dismiss")
        close.connect("clicked", lambda _b: handlers.dismiss(note))
        corner.add_overlay(close)
        top.append(corner)
        text.append(top)
        if note.summary:
            text.append(Gtk.Label(label=" ".join(note.summary.split()), css_classes=["summary"], xalign=0, wrap=True,
                                  wrap_mode=Pango.WrapMode.WORD_CHAR, lines=2,
                                  ellipsize=Pango.EllipsizeMode.END, max_width_chars=1))
        if note.body:
            body = Gtk.Label(css_classes=["body"], xalign=0, wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR,
                             lines=lines, ellipsize=Pango.EllipsizeMode.END, max_width_chars=1)
            body.set_markup(markup(note.body))
            text.append(body)
        if note.actions or note.code:
            actions = Gtk.Box(spacing=6, css_classes=["actions"])
            for key, label in note.actions[:3]:
                b = Gtk.Button(label=label, css_classes=["pill"])
                b.connect("clicked", lambda _b, k=key: handlers.action(note, k))
                actions.append(b)
            if note.code:
                b = Gtk.Button(label=f"Copy {note.code}", css_classes=["pill"])
                b.connect("clicked", lambda _b: handlers.copy_code(note))
                actions.append(b)
            text.append(actions)
        self.box.append(text)

        click = Gtk.GestureClick(button=0)
        click.connect("released", self.on_click)
        self.add_controller(click)

    @staticmethod
    def lead(note: Note) -> Gtk.Widget:
        tex = texture(note)
        if tex is not None:
            pic = Gtk.Image(paintable=tex, pixel_size=THUMB, css_classes=["thumb"], valign=Gtk.Align.START)
            pic.set_overflow(Gtk.Overflow.HIDDEN)  # (clips it to the rounded corners)
            return pic
        if note.icon and Gtk.IconTheme.get_for_display(Gdk.Display.get_default()).has_icon(note.icon):
            return Gtk.Image(icon_name=note.icon, pixel_size=32, css_classes=["app-icon"],
                             width_request=THUMB, valign=Gtk.Align.START)
        return Gtk.Label(label=GLYPH_BELL, css_classes=["glyph", "bell"], width_request=THUMB,
                         valign=Gtk.Align.START)

    def on_click(self, gesture, _n, _x, _y):
        if self.dragged or self.going:
            return
        if gesture.get_current_button() == 3:
            self.handlers.dismiss(self.note)
        elif gesture.get_current_button() == 1:
            self.handlers.activate(self.note)

    def tick(self) -> None:
        """Refresh the "2m ago"."""
        self.when.set_label(ago(self.note.at))
