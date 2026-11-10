"""The panel's three lists (places, servers, trusted networks), rebuilt only when what
they show changes. A mixin of VpnPanel (panel.py), which owns the widgets they fill."""

import json

from gi.repository import Gtk

from mars_shell.shared import rows
from mars_shell.shared.rows import Row, box, label

from .places import endpoint_host, flag, locations
from .tunnel import set_trusted

SEARCH_FROM = 8      # places before a search field earns its space
NAV = 28 + 10        # a sub-page's navigation bar and the air under it
GLYPH_HOME, GLYPH_EARTH = "\U000F02DC", "\U000F059F"
GLYPH_CHECK, GLYPH_NEXT, GLYPH_MINUS = "\U000F012C", "\U000F0142", "\U000F0376"


class Group(rows.Group):
    def add(self, widget: Gtk.Widget, indent: bool = False) -> Gtk.Widget:
        """indent: the hairline above starts at the text, for rows with a lead column."""
        super().add(widget)
        if indent and self.count > 1:
            widget.get_prev_sibling().add_css_class("indent")
        return widget


class Lists:
    """fill_places / fill_servers / fill_trusted: called from VpnPanel.refresh() for the page
    that's showing."""

    def fill_places(self, force: bool = False):
        query = self.search.get_text().strip().lower()
        groups = locations()
        shown = [(g["provider"], [c["key"] for c in g["countries"]], [p["title"] for p in g["servers"]])
                 for g in groups]
        key = (query, tuple(sorted(self.open)), json.dumps(shown))
        if key == self.listed and not force:
            return
        self.listed = key
        while child := self.places.get_first_child():
            self.places.remove(child)
        self.marks = {}
        total = sum(len(g["countries"]) + len(g["servers"]) for g in groups)
        self.search.set_visible(total >= SEARCH_FROM)
        scroll = self.places.get_parent().get_parent()
        fits = max(80, self.places_height - NAV - (40 if total >= SEARCH_FROM else 0))  # the search takes 40
        scroll.set_min_content_height(-1)  # GTK insists min <= max at every step
        scroll.set_max_content_height(fits)
        scroll.set_min_content_height(fits)
        first = True
        for g in groups:
            found = []
            for c in g["countries"]:
                cities = [x for x in c["cities"] if query in x["name"].lower()]
                hit = query in c["name"].lower()
                if query and not hit and not cities:
                    continue
                many = len(c["cities"]) > 1
                expanded = many and (c["key"] in self.open or bool(query and cities and not hit))
                if many:
                    disclose = Gtk.Button(child=label(GLYPH_NEXT, xalign=0.5), css_classes=["icon", "disclose"],
                                          tooltip_text="Cities")
                    if expanded:
                        disclose.add_css_class("open")
                    disclose.connect("clicked", lambda _b, k=c["key"]: self.toggle_cities(k))
                else:
                    disclose = box(False, "spacer")  # keeps the column
                row = Row(c["name"], lead=flag(c["cc"]) or GLYPH_EARTH, lead_cls="flag", check=True,
                          extra=disclose, on_click=lambda k=c["key"]: self.pick(k))
                self.marks[c["key"]] = row
                found.append(row)
                if expanded:
                    for x in (c["cities"] if hit or not query else cities):
                        city = Row(x["name"], lead="", check=True, size="short", extra=box(False, "spacer"),
                                   on_click=lambda k=x["key"]: self.pick(k))
                        self.marks[x["key"]] = city
                        found.append(city)
            for p in g["servers"]:
                if query and query not in p["title"].lower():
                    continue
                k = f"server/{p['name']}"
                row = Row(p["title"], lead=GLYPH_HOME if p["own"] else GLYPH_EARTH, check=True,
                          extra=box(False, "spacer"), on_click=lambda k=k: self.pick(k))
                self.marks[k] = row
                found.append(row)
            if not found:
                continue
            if len(groups) > 1:
                self.places.append(label(g["provider"], "header", *(["first"] if first else [])))
            elif not first:
                self.places.append(box(True, margin_top=14))
            first = False
            group = Group(self.places)
            for row in found:
                group.add(row.widget, indent=True)
        if first:
            self.places.append(label("No servers yet. Add some under Manage Servers." if not groups
                                     else "No matches", "footer"))
        self.mark_places()

    def on_search(self, _entry):
        if self.stack.get_visible_child_name() == "places":
            self.fill_places(force=True)

    def toggle_cities(self, key: str):
        self.open ^= {key}
        self.fill_places(force=True)

    def fill_servers(self):
        groups = locations()
        key = [(g["provider"], sum(len(c["servers"]) for c in g["countries"]), [p["title"] for p in g["servers"]])
               for g in groups] + [self.armed]
        if key == self.servers_listed:
            return
        self.servers_listed = key
        self.servers_group.clear()
        for g in groups:
            items = []
            if g["countries"]:
                names = [n for c in g["countries"] for n in c["servers"]]
                n = len(g["countries"])
                items.append((g["provider"], f"{len(names)} servers in {n} countr{'ies' if n != 1 else 'y'}",
                              GLYPH_EARTH, names + [p["name"] for p in g["servers"]]))
            else:
                for p in g["servers"]:
                    where = " · ".join([p["provider"]] + [endpoint_host(e) for e in p["endpoints"][:1]])
                    items.append((p["title"], where, GLYPH_HOME if p["own"] else GLYPH_EARTH, [p["name"]]))
            for title, sub, glyph, names in items:
                ident = f"remove:{title}"
                if self.armed == ident:
                    button = Gtk.Button(child=label("Remove", "danger", "strong"), css_classes=["plain", "remove"])
                else:
                    button = Gtk.Button(child=label(GLYPH_MINUS, xalign=0.5), css_classes=["icon", "minus"],
                                        tooltip_text="Remove")
                button.connect("clicked", lambda _b, i=ident, n=names: self.on_remove(i, n))
                row = Row(title, lead=glyph, sub=sub, trail=button, size="tall")
                self.servers_group.add(row.widget, indent=True)
        if not self.servers_group.count:
            self.servers_group.add(Row("No servers yet", title_cls=("sub",)).widget)

    def fill_trusted(self, trusted: list[str]):
        key = (tuple(trusted), self.ssid, self.armed)
        if key == self.trusted_listed:
            return
        self.trusted_listed = key
        self.trusted_group.clear()
        for ssid in trusted:
            button = Gtk.Button(child=label(GLYPH_MINUS, xalign=0.5), css_classes=["icon", "minus"],
                                tooltip_text="Stop trusting it")
            button.connect("clicked", lambda _b, s=ssid: (set_trusted(s, False), self.refresh()))
            self.trusted_group.add(Row(ssid, trail=button).widget)
        if self.ssid and self.ssid not in trusted:
            self.trusted_group.add(Row(f"Trust “{self.ssid}”", title_cls=("accent",),
                                       on_click=lambda: (set_trusted(self.ssid, True), self.refresh())).widget)
        if not self.trusted_group.count:
            self.trusted_group.add(Row("None", title_cls=("sub",)).widget)

    def mark_places(self):
        for key, row in self.marks.items():
            row.check.set_label(GLYPH_CHECK if key == self.here else "")
            (row.widget.add_css_class if key == self.busy else row.widget.remove_css_class)("pending")
