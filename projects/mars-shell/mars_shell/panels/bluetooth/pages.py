"""The Bluetooth panel's details page (a paired device's), and the pairing code that opens
under a device's row while it pairs."""

from gi.repository import GLib, Gtk

from mars_shell.shared.rows import Group, Row, box, label

from .bluez import kind


class Pages:
    """Part of BluetoothPanel (panel.py): built once, drawn from read()."""

    # ── the details page ──

    def build_details(self):
        page = self.details_page = self.page("details", "")
        self.d = {}
        self.action_group = Group(page)
        self.d["connect"] = Row("Connect", title_cls=("accent",), on_click=self.on_detail_connect)
        self.action_group.add(self.d["connect"].widget)

        self.info_group = Group(page)
        self.info_group.box.set_margin_top(14)
        for key, title in (("kind", "Type"), ("battery", "Battery"), ("address", "Address")):
            self.d[key] = Row(title, value="", value_cls=("num",))
            self.info_group.add(self.d[key].widget)
        self.d["address"].value.set_selectable(True)

        self.forget_group = Group(page)
        self.forget_group.box.set_margin_top(14)
        self.d["forget"] = Row("Forget This Device", title_cls=("danger",), on_click=self.on_forget)
        self.forget_group.add(self.d["forget"].widget)
        self.detail_status = label("", "footer", "error", wrap=True, max_width_chars=40, visible=False)
        page.append(self.detail_status)

    def draw_details(self, s):
        d = next((d for d in s.devices if d.path == self.detail and d.paired), None)
        if d is None or s.state != "on":  # forgotten, or Bluetooth went off
            self.go("main")
            return
        self.details_page.title.set_label(d.name)
        busy = self.busy.get(d.path)
        connect = self.d["connect"]
        connect.title.set_label({"connecting": "Connecting…", "disconnecting": "Disconnecting…"}.get(
            busy, "Disconnect" if d.connected else "Connect"))
        (connect.widget.add_css_class if busy else connect.widget.remove_css_class)("pending")
        self.d["kind"].value.set_label(kind(d.icon))
        self.d["address"].value.set_label(d.address)
        self.d["battery"].widget.set_visible(d.battery is not None)
        if d.battery is not None:
            self.d["battery"].value.set_label(f"{d.battery}%")
        self.relink(self.info_group)
        self.d["forget"].title.set_label("Click Again to Forget" if self.armed == d.path else "Forget This Device")
        error = self.errors.get(d.path)
        self.detail_status.set_visible(bool(error))
        if error:
            self.detail_status.set_label(error[0])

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

    # ── the pairing code, under its device's row ──

    def build_ask(self):
        self.ask = box(True, "ask")
        self.ask_msg = label("", "sub", wrap=True, max_width_chars=30)
        self.ask.append(self.ask_msg)
        self.ask_code = label("", "display", "num", "code")
        self.ask.append(self.ask_code)
        self.ask_entry = Gtk.Entry(css_classes=["field"], hexpand=True, margin_top=8)
        self.ask_entry.connect("activate", lambda _e: self.answer())
        self.ask_entry.connect("changed", lambda _e: self.ask_ok.set_sensitive(self.answer_text() is not None))
        self.ask.append(self.ask_entry)
        buttons = box(False, "buttons", spacing=8, halign=Gtk.Align.END)
        self.ask_cancel = Gtk.Button(child=label("Cancel"), css_classes=["plain"])
        self.ask_cancel.connect("clicked", lambda _b: self.cancel_pairing())
        buttons.append(self.ask_cancel)
        self.ask_ok = Gtk.Button(child=label("Pair"), css_classes=["primary"])
        self.ask_ok.connect("clicked", lambda _b: self.answer())
        buttons.append(self.ask_ok)
        self.ask.append(buttons)

    def unplace_ask(self):
        if self.ask.get_parent():
            self.ask.get_parent().remove(self.ask)

    def show_prompt(self, d):
        """Fill the code box in for what the agent asked (self.prompt), under d's row."""
        p = self.prompt
        name = f"“{d.name}”"
        self.ask_msg.set_label({
            "confirm": f"Check that {name} shows this code:",
            "passkey-shown": f"Type this code on {name}, then press Return:",
            "pin-shown": f"Type this PIN on {name}:",
            "pin": f"Enter the PIN for {name}. It's often 0000 or 1234.",
            "passkey": f"Enter the code {name} shows.",
        }[p.kind])
        shown = p.kind in ("confirm", "passkey-shown", "pin-shown")
        self.ask_code.set_visible(shown)
        if shown:  # digits typed on the device so far are dimmed
            typed = min(p.entered, len(p.code))
            done, rest = GLib.markup_escape_text(p.code[:typed]), GLib.markup_escape_text(p.code[typed:])
            self.ask_code.set_markup(f'<span alpha="40%">{done}</span>{rest}' if typed else rest)
        typing = p.kind in ("pin", "passkey")
        self.ask_entry.set_visible(typing)
        self.ask_ok.set_visible(p.kind in ("confirm", "pin", "passkey"))
        self.ask_ok.set_sensitive(not typing or self.answer_text() is not None)
        if typing:
            self.ask_entry.set_placeholder_text("6-digit code" if p.kind == "passkey" else "PIN")
            self.ask_entry.set_max_length(6 if p.kind == "passkey" else 16)
            self.ask_entry.set_input_purpose(Gtk.InputPurpose.DIGITS if p.kind == "passkey"
                                             else Gtk.InputPurpose.FREE_FORM)
            self.ask_entry.grab_focus()
        elif p.kind == "confirm":
            self.ask_ok.grab_focus()
        GLib.idle_add(self.reveal_ask)

    def reveal_ask(self):
        """Scroll the lists so the code box shows, its device's row included."""
        if not self.ask.get_parent():
            return GLib.SOURCE_REMOVE
        ok, bounds = self.ask.compute_bounds(self.lists)
        if ok:
            adj = self.scroll.get_vadjustment()
            top = bounds.get_y() - 48  # its device's row
            bottom = bounds.get_y() + bounds.get_height()
            if bottom > adj.get_value() + adj.get_page_size():
                adj.set_value(min(top, bottom - adj.get_page_size()))
            elif top < adj.get_value():
                adj.set_value(max(0, top))
        return GLib.SOURCE_REMOVE
