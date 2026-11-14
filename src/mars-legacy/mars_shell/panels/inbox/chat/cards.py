"""What a message shows besides its text, each as a card inside the bubble: a link's preview,
a place, a contact card, a document. A click on a link's or a place's card opens it in the
browser; on a document's, fetches it and opens it in its app (on_open); a contact's has a
button to message them (on_chat) where WhatsApp knows them."""

from urllib.parse import urlparse

from gi.repository import Gdk, Gio, Gtk, Pango

from mars_shell.shared.avatar import Avatar
from mars_shell.shared.rows import box, label

from .photo import Photo, preview
from .map import Map

GLYPH_FILE = "\U000F0214"     # a page with a folded corner
GLYPH_PDF = "\U000F0226"
GLYPH_SHEET = "\U000F021B"
GLYPH_SLIDES = "\U000F0227"
GLYPH_ZIP = "\U000F05C4"
GLYPH_TEXT = "\U000F0219"
GLYPH_PLACE = "\U000F034E"


def open_uri(uri: str) -> None:
    if uri:
        Gtk.UriLauncher.new(uri).launch(None, None, None)


def clickable(widget: Gtk.Widget, fn) -> None:
    widget.set_cursor(Gdk.Cursor.new_from_name("pointer"))
    click = Gtk.GestureClick()
    click.connect("released", lambda *_: fn())
    widget.add_controller(click)


def lines(text: str, css: str, n: int, chars: int) -> Gtk.Label:
    return label(" ".join(text.split()), css, xalign=0, wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR, lines=n,
                 ellipsize=Pango.EllipsizeMode.END, max_width_chars=chars)


def site(url: str) -> str:
    host = urlparse(url if "://" in url else f"https://{url}").hostname or ""
    return host.removeprefix("www.")


def link(message: dict, chars: int, across: int = 300) -> Gtk.Widget:
    """A link's preview: its picture, title, a line of what it is, and its site. A wide
    picture that came large goes across the top (as a phone shows it); otherwise it is a
    small square beside the words."""
    w, h = message.get("width", 0), message.get("height", 0)
    wide = bool(message.get("poster")) and w >= 1.3 * h > 0
    card = box(True if wide else False, "card", "link", *(["wide"] if wide else []),
               halign=Gtk.Align.START if wide else Gtk.Align.FILL)
    if wide:
        photo = Photo(None, across, round(across * min(h / w, 0.6)))
        photo.load(message["poster"])
        card.append(photo)
    else:
        thumb = preview(message["thumb"]) if message.get("thumb") else None
        if message.get("poster") or thumb is not None:
            photo = Photo(thumb, 64, 64, valign=Gtk.Align.START)
            if message.get("poster"):
                photo.load(message["poster"])  # (sharper than the preview inside the message)
            card.append(photo)
    words = box(True, hexpand=not wide, valign=Gtk.Align.CENTER)  # (wide: as wide as the picture)
    room = 1 if wide else chars - 10
    words.append(lines(message.get("title", ""), "title", 2, room))
    if message.get("description"):
        words.append(lines(message["description"], "description", 2, room))
    if message.get("url"):
        words.append(label(site(message["url"]), "site", xalign=0, ellipsize=Pango.EllipsizeMode.END))
    card.append(words)
    url = message.get("url", "")
    if url:
        card.set_tooltip_text(url)
        clickable(card, lambda: open_uri(url if "://" in url else f"https://{url}"))
    return card


def place(message: dict, across: int) -> Gtk.Widget:
    """A place: the map the sender's phone drew of it (or one of ours: map.py), its name and address."""
    card = box(True, "card", "place")
    thumb = preview(message["thumb"]) if message.get("thumb") else None
    lat, lon = message.get("latitude", 0.0), message.get("longitude", 0.0)
    if thumb is not None:
        card.append(Photo(thumb, across, round(across * 0.5)))
    elif lat or lon:  # (no picture came with it: a map of our own)
        card.append(Map(lat, lon, across, round(across * 0.5)))
    words = box(False)
    words.append(label(GLYPH_PLACE, "glyph", "kind", valign=Gtk.Align.START))
    column = box(True, hexpand=True)
    column.append(lines(message.get("title") or "Location", "title", 2, across // 8))
    if message.get("description"):
        column.append(lines(message["description"], "description", 2, across // 8))
    elif lat or lon:
        column.append(label(f"{lat:.5f}, {lon:.5f}", "description", "num", xalign=0))
    words.append(column)
    card.append(words)
    url = message.get("url", "")
    if url:
        card.set_tooltip_text("Open the map")
        clickable(card, lambda: open_uri(url))
    return card


def contact(message: dict, on_chat=None) -> Gtk.Widget:
    """A contact card: each person on it, their number, and a button to message them."""
    card = box(True, "card", "contact")
    for person in message.get("people", []) or [f"{message.get('title', '')}\t\t"]:
        name, number, chat_id = (person.split("\t") + ["", "", ""])[:3]
        row = box(False, "person")
        avatar = Avatar(36)
        avatar.set(name or number)
        row.append(avatar)
        column = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        column.append(label(name or number or "Contact", "title", xalign=0, ellipsize=Pango.EllipsizeMode.END))
        if number:
            column.append(label(number, "description", "num", xalign=0, selectable=True))
        row.append(column)
        if chat_id and on_chat is not None:
            button = Gtk.Button(label="Message", css_classes=["pill"], valign=Gtk.Align.CENTER, focusable=False)
            button.connect("clicked", lambda _b, chat_id=chat_id, name=name: on_chat(chat_id, name))
            row.append(button)
        card.append(row)
    return card


def kind_of(mime: str, name: str) -> tuple[str, str]:
    """(glyph, short name) for a document's type."""
    ext = name.rsplit(".", 1)[-1].lower() if "." in name else ""
    if mime == "application/pdf" or ext == "pdf":
        return GLYPH_PDF, "PDF"
    if "spreadsheet" in mime or "excel" in mime or ext in ("xls", "xlsx", "ods", "csv"):
        return GLYPH_SHEET, ext.upper() or "Sheet"
    if "presentation" in mime or "powerpoint" in mime or ext in ("ppt", "pptx", "odp", "key"):
        return GLYPH_SLIDES, ext.upper() or "Slides"
    if mime in ("application/zip", "application/x-7z-compressed", "application/x-rar-compressed") \
            or ext in ("zip", "7z", "rar", "tar", "gz"):
        return GLYPH_ZIP, ext.upper()
    if mime.startswith("text/") or ext in ("txt", "md", "doc", "docx", "odt", "rtf"):
        return GLYPH_TEXT, ext.upper() or "Text"
    if ext:
        return GLYPH_FILE, ext.upper()
    return GLYPH_FILE, Gio.content_type_get_description(mime) if mime else "File"


def size_text(size: int) -> str:
    return f"{size / 1e6:.1f} MB" if size >= 1e5 else f"{max(1, round(size / 1e3))} kB"


def document(message: dict, across: int, on_open) -> Gtk.Widget:
    """A document: its first page where the sender's app drew one (else a mark of its
    kind), its name, and what it is."""
    card = box(True, "card", "document")
    name = message.get("title") or "Document"
    glyph, what = kind_of(message.get("mime", ""), name)
    row = box(False)
    # its first page, small (the preview that comes with it is a page in ~70 px), else its kind
    thumb = preview(message["thumb"]) if message.get("thumb") else None
    if thumb is not None:
        w, h = thumb.get_width(), thumb.get_height()
        page = Photo(thumb, 44, min(62, round(44 * h / max(1, w))), valign=Gtk.Align.CENTER, css_classes=["page"])
        row.append(page)
    else:
        row.append(label(glyph, "glyph", "doc", valign=Gtk.Align.CENTER))
    column = box(True, hexpand=True, valign=Gtk.Align.CENTER)
    column.append(lines(name, "title", 2, across // 8))
    said = [what] if what else []
    if message.get("pages"):
        said.append(f"{message['pages']} page{'s' if message['pages'] != 1 else ''}")
    if message.get("size"):
        said.append(size_text(message["size"]))
    column.append(label(" · ".join(said), "description", xalign=0))
    row.append(column)
    card.append(row)
    card.set_tooltip_text("Open it" if message.get("media") else "Fetch and open it")
    clickable(card, on_open)
    return card
