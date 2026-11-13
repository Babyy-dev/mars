"""PlaceForm: sharing a place, above the message field. A place is found by its name on
OpenStreetMap (Nominatim: what's typed goes to it, nothing else); the matches show as
rows (name, then where it is), and clicking one sends it. on_send(latitude, longitude,
name, address); on_close() when it's put away.

Nominatim asks for one search a second at most and a name for who asks: a search waits
until typing pauses (SEARCH_MS), and the newest one wins."""

import json
import threading
import urllib.parse
import urllib.request

from gi.repository import GLib, Gtk, Pango

from mars_shell.shared.rows import box, label

from ..look import GLYPH_CLOSE, KIND_GLYPHS

SEARCH_URL = "https://nominatim.openstreetmap.org/search"
AGENT = "mars-shell inbox (place sharing)"
SEARCH_MS = 700
MATCHES = 6
TIMEOUT_S = 8


def search(query: str) -> list[dict]:
    """Places called `query`: [{name, address, latitude, longitude}] (blocking: a thread's)."""
    url = SEARCH_URL + "?" + urllib.parse.urlencode(
        {"q": query, "format": "jsonv2", "limit": MATCHES, "addressdetails": 0})
    request = urllib.request.Request(url, headers={"User-Agent": AGENT, "Accept-Language": "en"})
    with urllib.request.urlopen(request, timeout=TIMEOUT_S) as reply:
        found = json.load(reply)
    places = []
    for place in found:
        whole = place.get("display_name", "")
        name = place.get("name") or whole.split(",", 1)[0]
        address = whole[len(name):].lstrip(", ") if whole.startswith(name) else whole
        try:
            places.append({"name": name, "address": address,
                           "latitude": float(place["lat"]), "longitude": float(place["lon"])})
        except (KeyError, ValueError):
            continue
    return places


class PlaceForm(Gtk.Box):
    def __init__(self, on_send, on_close):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["attached", "placing"], visible=False)
        self.on_send, self.on_close = on_send, on_close
        self.timer = 0
        self.asking = 0  # the newest search's number: older answers are dropped
        head = box(False)
        head.append(label(KIND_GLYPHS["location"], "glyph", "kind"))
        head.append(label("Share a place", "title", xalign=0, hexpand=True))
        close = Gtk.Button(label=GLYPH_CLOSE, css_classes=["icon"], tooltip_text="Don't share one (Escape)",
                           focusable=False)
        close.connect("clicked", lambda _b: self.on_close())
        head.append(close)
        self.append(head)
        self.query = Gtk.SearchEntry(placeholder_text="Search for a place", css_classes=["search-field"])
        self.query.connect("search-changed", lambda _e: self.wait())
        self.query.connect("activate", lambda _e: self.pick_first())
        self.append(self.query)
        self.state = label("", "sub", xalign=0, visible=False)
        self.append(self.state)
        self.list = box(True, "places")
        self.append(self.list)
        self.found: list[dict] = []

    def open(self) -> None:
        self.query.set_text("")
        self.show_places([])
        self.set_visible(True)
        self.query.grab_focus()

    def close(self) -> None:
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0
        self.asking += 1
        self.set_visible(False)

    def wait(self) -> None:
        if self.timer:
            GLib.source_remove(self.timer)
        self.timer = GLib.timeout_add(SEARCH_MS, self.ask)

    def ask(self) -> bool:
        self.timer = 0
        query = self.query.get_text().strip()
        self.asking += 1
        if len(query) < 2:
            self.show_places([])
            return GLib.SOURCE_REMOVE
        asking = self.asking
        self.say("Searching…")

        def run():
            try:
                places, error = search(query), None
            except Exception as e:  # (no network, a refusal, a timeout)
                places, error = [], str(e)
            GLib.idle_add(lambda: self.answered(asking, places, error) and False)
        threading.Thread(target=run, daemon=True).start()
        return GLib.SOURCE_REMOVE

    def answered(self, asking: int, places: list[dict], error: str | None) -> None:
        if asking != self.asking:
            return
        if error:
            self.show_places([])
            self.say("Places can't be searched right now")
            return
        self.show_places(places)
        if not places:
            self.say("Nothing found by that name")

    def say(self, text: str) -> None:
        self.state.set_label(text)
        self.state.set_visible(bool(text))

    def show_places(self, places: list[dict]) -> None:
        self.found = places
        self.say("")
        while child := self.list.get_first_child():
            self.list.remove(child)
        for place in places:
            button = Gtk.Button(css_classes=["plain", "place"], focusable=False)
            column = box(True)
            column.append(label(place["name"], "name", xalign=0, ellipsize=Pango.EllipsizeMode.END))
            if place["address"]:
                column.append(label(place["address"], "sub", xalign=0, ellipsize=Pango.EllipsizeMode.END))
            button.set_child(column)
            button.connect("clicked", lambda _b, p=place: self.send(p))
            self.list.append(button)

    def pick_first(self) -> None:
        if self.found:
            self.send(self.found[0])

    def send(self, place: dict) -> None:
        self.on_send(place["latitude"], place["longitude"], place["name"], place["address"])
