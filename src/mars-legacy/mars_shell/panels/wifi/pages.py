"""The Wi-Fi panel's sub-pages: the details of a network, Other Network, Saved Networks."""

from gi.repository import Gtk

from mars_shell.shared.elastic import elastic
from mars_shell.shared.rows import Group, Row, box, label

from .iwd import ago, band, duration, quality, rate, security
from .look import HIDDEN_NOTE, LIST_MAX


class Pages:
    """Part of WifiPanel (panel.py): the sub-pages, built once and drawn from read()."""

    def build_details(self):
        page = self.details_page = self.pages.page("details", "")
        self.d = {}
        self.link_group = Group(page)
        for key, title in (("signal", "Signal"), ("band", "Band"), ("speed", "Link Speed"),
                           ("security", "Security"), ("time", "Connected For")):
            self.d[key] = Row(title, value="", value_cls=("num",))
            self.link_group.add(self.d[key].widget)
        self.addr_header = label("Addresses", "header")
        page.append(self.addr_header)
        self.addr_group = Group(page)
        for key, title in (("ip4", "IP Address"), ("ip6", "IPv6 Address"), ("router", "Router"),
                           ("dns", "DNS"), ("bssid", "Access Point")):
            self.d[key] = Row(title, value="", value_cls=("num",))
            self.d[key].value.set_selectable(True)
            self.addr_group.add(self.d[key].widget)

        self.known_group = Group(page)
        self.known_group.box.set_margin_top(14)
        self.auto = Gtk.Switch()
        self.auto.connect("state-set", self.on_auto)
        self.d["auto"] = Row("Auto-Join", trail=self.auto)
        self.known_group.add(self.d["auto"].widget)
        self.d["kind"] = Row("Security", value="")
        self.known_group.add(self.d["kind"].widget)
        self.d["last"] = Row("Last Joined", value="")
        self.known_group.add(self.d["last"].widget)

        self.action_group = Group(page)
        self.action_group.box.set_margin_top(14)
        self.d["join"] = Row("Join This Network", title_cls=("accent",), on_click=self.on_detail_join)
        self.action_group.add(self.d["join"].widget)
        self.d["disconnect"] = Row("Disconnect", title_cls=("accent",), on_click=self.on_disconnect)
        self.action_group.add(self.d["disconnect"].widget)
        self.d["forget"] = Row("Forget This Network", title_cls=("danger",), on_click=self.on_forget)
        self.action_group.add(self.d["forget"].widget)

    def build_other(self):
        page = self.pages.page("other", "Other Network")
        self.hidden_name = Gtk.Entry(placeholder_text="Network name", css_classes=["field", "stacked"])
        self.hidden_pass = Gtk.PasswordEntry(show_peek_icon=True, placeholder_text="Password (none if open)",
                                             css_classes=["field", "stacked"])
        self.hidden_name.connect("activate", lambda _e: self.hidden_pass.grab_focus())
        self.hidden_name.connect("changed", lambda _e: self.hidden_join.set_sensitive(
            bool(self.hidden_name.get_text().strip())))
        self.hidden_pass.connect("activate", lambda _e: self.on_join_hidden())
        page.append(self.hidden_name)
        page.append(self.hidden_pass)
        self.hidden_join = Gtk.Button(child=label("Join", xalign=0.5), css_classes=["primary"], sensitive=False)
        self.hidden_join.connect("clicked", lambda _b: self.on_join_hidden())
        page.append(self.hidden_join)
        self.hidden_msg = label(HIDDEN_NOTE, "footer", wrap=True, max_width_chars=40)
        page.append(self.hidden_msg)

        page.append(label("WPS", "header"))
        g = Group(page)
        self.wps_row = Row("Push Button", sub="Press the router's WPS button, then this",
                           on_click=self.on_wps)
        g.add(self.wps_row.widget)

    def build_saved(self):
        page = self.pages.page("saved", "Saved Networks")
        content = box(True)
        page.append(elastic(Gtk.ScrolledWindow(child=content, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                               propagate_natural_height=True,
                                               max_content_height=LIST_MAX + 120)))
        self.saved_group = Group(content)
        content.append(label("Wi-Fi joins these by itself when they're in range, unless Auto-Join is "
                             "off. Forgetting one deletes its password.", "footer", wrap=True,
                             max_width_chars=40))

    def draw_details(self, s):
        path = self.detail
        k = next((k for k in s.known if k.path == path), None)
        n = next((n for n in s.networks if n.path == path or (k and n.known == k.path)), None)
        if k is None and n is None:  # forgotten, or out of range and never saved
            self.go(self.detail_from)
            return
        name = (k or n).name
        self.details_page.title.set_label(name)
        self.details_page.back.label.set_label("Saved" if self.detail_from == "saved" else "Wi-Fi")
        joined = bool(n and n.path == s.connected and s.state in ("connected", "roaming"))
        d = self.d
        diag = self.diag if joined else None
        self.link_group.box.set_visible(joined)
        self.addr_header.set_visible(joined)
        self.addr_group.box.set_visible(joined)
        if joined:
            rssi = diag.get("RSSI") if diag else n.dbm
            d["signal"].value.set_label(f"{quality(rssi)} · {rssi:.0f} dBm" if rssi is not None else "—")
            if diag:
                d["band"].value.set_label(f"{band(diag.get('Frequency', 0))} · Channel {diag.get('Channel', '?')}")
                d["speed"].value.set_label(f"↓ {rate(diag.get('RxBitrate'))}   ↑ {rate(diag.get('TxBitrate'))}")
                d["security"].value.set_label(diag.get("Security", security(n.kind)))
                d["time"].value.set_label(duration(diag["ConnectedTime"]) if "ConnectedTime" in diag else "—")
                d["bssid"].value.set_label(diag.get("ConnectedBss", "—").upper())
            info = self.info if self.info_for == n.path else {}
            for key in ("ip4", "ip6", "router", "dns"):
                d[key].value.set_label(info.get(key) or "—")
                d[key].widget.set_visible(key != "ip6" or bool(info.get("ip6")))
            self.relink(self.addr_group)

        self.known_group.box.set_visible(k is not None)
        if k:
            self.auto.set_state(k.auto)
            self.auto.set_active(k.auto)
            d["kind"].value.set_label(security(k.kind) + (" · Hidden" if k.hidden else ""))
            d["kind"].widget.set_visible(not joined)
            d["last"].value.set_label(ago(k.last).removeprefix("Joined ").capitalize() if k.last else "Never")
            d["last"].widget.set_visible(not joined)
        d["join"].widget.set_visible(bool(n and not joined))
        d["disconnect"].widget.set_visible(joined)
        d["forget"].widget.set_visible(k is not None)
        self.relink(self.known_group)
        self.relink(self.action_group)

    @staticmethod
    def relink(group: Group):
        """Separators only between rows that show."""
        child, seen = group.box.get_first_child(), False
        pending_sep = None
        while child:
            if isinstance(child, Gtk.Separator):
                child.set_visible(False)
                pending_sep = child
            elif child.get_visible():
                if seen and pending_sep:
                    pending_sep.set_visible(True)
                seen, pending_sep = True, None
            child = child.get_next_sibling()

    def draw_saved(self, s):
        known = sorted(s.known, key=lambda k: k.last or "", reverse=True)
        key = [(k.path, k.name, k.hidden, k.auto, k.last) for k in known]
        if key == self.saved_listed:
            return
        self.saved_listed = key
        self.saved_group.clear()
        for k in known:
            bits = [ago(k.last)]
            if k.hidden:
                bits.append("Hidden")
            if not k.auto:
                bits.append("Auto-Join off")
            self.saved_group.add(Row(k.name, sub=" · ".join(b for b in bits if b), chevron=True, size="tall",
                                     on_click=lambda p=k.path: self.open_details(p, "saved")).widget)
        if not known:
            self.saved_group.add(Row("None yet", title_cls=("sub",)).widget)

    def draw_other(self, s):
        if self.hidden:
            self.hidden_join.set_sensitive(False)
            self.hidden_join.get_child().set_label("Joining…")
        else:
            self.hidden_join.get_child().set_label("Join")
            self.hidden_join.set_sensitive(bool(self.hidden_name.get_text().strip()))
        failed = None if self.wps else self.errors.get("wps")
        self.wps_row.sub.set_label("Waiting for the router… click to stop" if self.wps
                                   else failed[0] if failed else "Press the router's WPS button, then this")
        (self.wps_row.sub.add_css_class if failed else self.wps_row.sub.remove_css_class)("error")
